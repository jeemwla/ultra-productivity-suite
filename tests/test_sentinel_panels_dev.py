"""PC Sentinel panels, PSU check, console decoding, install finders and the feedback inbox.

Run from the repo root:  python -W ignore -m unittest tests.test_sentinel_panels_dev -v
"""
import os
import sys
import time
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "pc_sentinel"))
sys.path.insert(0, str(ROOT / "core"))
sys.path.insert(0, str(ROOT / "tests"))

from backend import console_text, display_details, hardware_info, lhm_collector, native_sensors, preferences, psu_check, system_tools  # noqa: E402


class PsuVerdict(unittest.TestCase):
    def est(self, cpu="AMD Ryzen 7 9800X3D 8-Core Processor", gpus=("NVIDIA GeForce RTX 5090",)):
        return psu_check.estimate(cpu, list(gpus), 16)

    def test_rtx_5090_on_650_w_is_flagged_too_small_with_the_numbers(self):
        e = self.est()
        self.assertEqual(e["need_watts"], e["cpu"]["watts"] + e["gpu_watts"] + e["rest_watts"])
        self.assertGreater(e["need_watts"], 650)
        self.assertEqual(e["recommended_watts"] % 50, 0)
        self.assertGreaterEqual(e["recommended_watts"], e["need_watts"] * 1.2)
        v = psu_check.verdict(650, e)
        self.assertEqual((v["state"], v["severity"]), ("too_small", "danger"))
        self.assertEqual(v["margin_watts"], 650 - e["need_watts"])
        self.assertIn(f"{e['need_watts'] - 650} W short", v["title"])
        self.assertIn(str(e["recommended_watts"]), v["text"])

    def test_tight_and_comfortable_margins(self):
        e = self.est()
        tight = psu_check.verdict(e["need_watts"] + 20, e)
        self.assertEqual((tight["state"], tight["severity"]), ("tight", "warning"))
        good = psu_check.verdict(e["recommended_watts"], e)
        self.assertEqual((good["state"], good["severity"]), ("good", "ok"))
        self.assertEqual(good["margin_watts"], e["recommended_watts"] - e["need_watts"])
        self.assertEqual(good["margin_pct"], round(good["margin_watts"] * 100 / e["need_watts"]))
        self.assertEqual(good["notes"], [])

    def test_missing_or_absurd_rating_asks_for_one(self):
        e = self.est()
        for bad in (None, True, 0, 10, 99999, "650"):
            v = psu_check.verdict(bad, e)
            self.assertEqual(v["state"], "no_rating", bad)
            self.assertIn(str(e["need_watts"]), v["text"])

    def test_integrated_graphics_add_nothing_and_unknown_parts_are_flagged(self):
        e = psu_check.estimate("Intel(R) Core(TM) i5-12400", ["Intel(R) UHD Graphics 730"], 12)
        self.assertEqual((e["gpus"], e["gpu_watts"]), ([], 0))
        odd = psu_check.estimate("Mystery CPU 9000", ["Acme Graphics X1"], 32)
        self.assertFalse(odd["cpu"]["known"])
        self.assertEqual(odd["gpus"][0]["watts"], psu_check.UNKNOWN_GPU_W)
        self.assertTrue(psu_check.verdict(2000, odd)["notes"])

    def test_laptops_are_not_applicable(self):
        self.assertEqual(psu_check.check(650, {"type": "laptop"})["state"], "not_applicable")
        desk = psu_check.check(650, {"type": "desktop", "cpu": "AMD Ryzen 7 9800X3D", "gpus": ["NVIDIA GeForce RTX 5090"], "threads": 16})
        self.assertEqual(desk["state"], "too_small")


class ConsoleText(unittest.TestCase):
    def test_utf8_with_and_without_bom_then_code_pages(self):
        self.assertEqual(console_text.decode("café".encode("utf-8")), "café")
        self.assertEqual(console_text.decode(b"\xef\xbb\xbfOK"), "OK")
        self.assertEqual(console_text.decode("café".encode("cp850"), pages=[850, 1252]), "café")
        self.assertEqual(console_text.decode("café".encode("cp1252"), pages=[1252]), "café")
        self.assertEqual(console_text.decode(b"\xff\xfe", pages=[]), "\ufffd\ufffd")

    def test_non_bytes(self):
        self.assertEqual(console_text.decode(None), "")
        self.assertEqual(console_text.decode("text"), "text")
        self.assertEqual(console_text.decode(42), "")

    def test_powershell_failure_is_empty_text(self):
        with patch.object(console_text.subprocess, "run", side_effect=OSError("missing")):
            self.assertEqual(console_text.powershell("Get-Date"), "")


class InstallFinders(unittest.TestCase):
    def test_lhm_found_in_a_machine_wide_winget_folder_on_another_drive(self):
        env = {"ProgramW6432": r"E:\Program Files", "ProgramFiles": r"E:\Program Files"}
        pkg = os.path.join(r"E:\Program Files", "WinGet", "Packages")
        exe = os.path.join(pkg, "LibreHardwareMonitor.LibreHardwareMonitor_Microsoft.Winget.Source_8wekyb3d8bbwe",
                           system_tools.LHM_EXE)
        with patch("shutil.which", return_value=None):
            found = system_tools.find_lhm(env, running=[], exists=lambda p: p == exe, isdir=lambda p: p == pkg,
                                          listdir=lambda p: [os.path.basename(os.path.dirname(exe)), "Other.App"])
        self.assertEqual(found, exe)

    def test_a_running_copy_wins_and_nothing_found_is_none(self):
        running = r"F:\Tools\LHM\LibreHardwareMonitor.exe"
        with patch("shutil.which", return_value=None):
            self.assertEqual(system_tools.find_lhm({}, running=[running], exists=lambda p: True, isdir=lambda p: False,
                                                   listdir=lambda p: []), running)
            self.assertIsNone(system_tools.find_lhm({"LOCALAPPDATA": r"C:\u\AppData\Local"}, running=[],
                                                    exists=lambda p: False, isdir=lambda p: False, listdir=lambda p: []))

    def test_nvidia_smi_from_path_then_the_windows_folder_on_any_drive(self):
        self.assertEqual(native_sensors.nvidia_smi_path({}, exists=lambda p: False, which=lambda n: r"X:\bin\nvidia-smi.exe"),
                         r"X:\bin\nvidia-smi.exe")
        want = os.path.join(r"D:\Windows", "System32", "nvidia-smi.exe")
        self.assertEqual(native_sensors.nvidia_smi_path({"SystemRoot": r"D:\Windows"}, exists=lambda p: p == want,
                                                        which=lambda n: None), want)
        self.assertIsNone(native_sensors.nvidia_smi_path({}, exists=lambda p: False, which=lambda n: None))

    def test_fancontrol_bases_cover_running_onedrive_documents_and_every_drive(self):
        env = {"ProgramFiles": r"C:\Program Files", "USERPROFILE": r"C:\Users\pat"}
        bases = lhm_collector.fancontrol_bases(env, running_exes=[r"G:\Apps\FanControl\FanControl.exe"],
                                               documents=r"C:\Users\pat\OneDrive\Documents", drives=["C:\\", "E:\\"])
        self.assertEqual(bases[0], r"G:\Apps\FanControl")
        for want in (os.path.join(r"C:\Users\pat\OneDrive\Documents", "FanControl"),
                     os.path.join(r"C:\Users\pat", "Documents", "FanControl"), os.path.join("E:\\", "FanControl")):
            self.assertIn(want, bases)
        self.assertEqual(len(bases), len({os.path.normcase(b) for b in bases}))
        self.assertNotIn(r"D:\FanControl", bases)


class PowerPlanSwitch(unittest.TestCase):
    LIST = ("Power Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced) *\n"
            "Power Scheme GUID: 8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C  (High performance)\n")

    def run_stage(self, guid):
        calls = []

        def fake(args, timeout=20):
            calls.append(args)
            out = self.LIST if args[:2] == ["powercfg", "/list"] else ""
            return system_tools.subprocess.CompletedProcess(args, 0, out, "")
        with patch.object(system_tools, "IS_WIN", True), patch.object(system_tools, "_run", fake):
            system_tools.set_power_plan(guid)
        return [c for c in calls if c[:2] == ["powercfg", "/setactive"]]

    def test_only_a_listed_plan_is_activated_with_windows_spelling(self):
        self.assertEqual(self.run_stage("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"),
                         [["powercfg", "/setactive", "8C5E7FDA-E8BF-4A96-9A85-A6E23A8C635C"]])
        from fastapi import HTTPException
        with self.assertRaises(HTTPException) as ctx:
            self.run_stage("00000000-0000-0000-0000-000000000000")
        self.assertEqual(ctx.exception.status_code, 400)


class DisplayDetails(unittest.TestCase):
    def test_color_state_old_and_new_windows(self):
        self.assertEqual(display_details.color_state(0b11, 10),
                         {"hdr_supported": True, "hdr_on": True, "bits_per_color": 10, "color_mode": "HDR"})
        self.assertEqual(display_details.color_state(0b01, 8)["hdr_on"], False)
        v2 = display_details.color_state(1 << 4, 8, mode=0, v2=True)
        self.assertEqual((v2["hdr_supported"], v2["hdr_on"], v2["color_mode"]), (True, False, "SDR"))
        self.assertTrue(display_details.color_state(1 << 4, 10, mode=2, v2=True)["hdr_on"])
        self.assertIsNone(display_details.color_state(0, 0)["bits_per_color"])

    def test_edid_size_and_diagonal(self):
        edid = bytearray(128)
        edid[:8] = b"\x00\xff\xff\xff\xff\xff\xff\x00"
        edid[21], edid[22] = 60, 34
        self.assertEqual(display_details.edid_size_cm(bytes(edid)), (60, 34))
        self.assertEqual(display_details.diagonal_inches((60, 34)), 27.2)
        edid[21] = 0
        self.assertIsNone(display_details.edid_size_cm(bytes(edid)))
        self.assertIsNone(display_details.edid_size_cm(b"short"))
        self.assertIsNone(display_details.diagonal_inches(None))

    def test_merge_adds_fields_without_touching_existing_ones(self):
        row = display_details.merge({"device": r"\\.\DISPLAY1", "hz": 144},
                                    {r"\\.\display1": {"connection": "DisplayPort", "hdr_on": False, "scale_pct": 125}})
        self.assertEqual((row["hz"], row["connection"], row["scale_pct"], row["size_in"]), (144, "DisplayPort", 125, None))
        self.assertEqual(display_details.connection_name(5), "HDMI")
        self.assertIsNone(display_details.connection_name("5"))


class HardwareSummary(unittest.TestCase):
    RAW = {
        "gpus": [{"Name": "NVIDIA GeForce RTX 4070", "DriverVersion": "32.0.15.6094", "DriverDate": "/Date(1730419200000)/",
                  "AdapterRAM": 4293918720, "PNPDeviceID": "PCI\\VEN_10DE&DEV_2786", "CurrentHorizontalResolution": 2560},
                 {"Name": "Microsoft Basic Display Adapter"}],
        "vram": [{"desc": "NVIDIA GeForce RTX 4070", "mem": 12884901888}],
        "mem": [{"DeviceLocator": "DIMM 1", "BankLabel": "BANK 0", "Capacity": 17179869184, "Speed": 6000, "ConfiguredClockSpeed": 4800,
                 "Manufacturer": "Kingston", "PartNumber": "KF560C36-16", "SMBIOSMemoryType": 34, "FormFactor": 8},
                {"DeviceLocator": "DIMM 1", "BankLabel": "BANK 2", "Capacity": 17179869184, "Speed": 6000, "ConfiguredClockSpeed": 4800,
                 "Manufacturer": "Kingston", "PartNumber": "KF560C36-16", "SMBIOSMemoryType": 34, "FormFactor": 8}],
        "memarr": {"MemoryDevices": 4, "Use": 3},
        "net": [{"Name": "Ethernet", "InterfaceDescription": "Intel(R) Ethernet Controller I225-V", "Status": "Up",
                 "ReceiveLinkSpeed": 2500000000, "PhysicalMediaType": "802.3", "Virtual": False, "HardwareInterface": True},
                {"Name": "vEthernet (WSL)", "InterfaceDescription": "Hyper-V Virtual Ethernet Adapter", "Status": "Up", "Virtual": True}],
        "cpu": {"Name": "AMD Ryzen 7 7800X3D 8-Core Processor", "NumberOfCores": 8, "NumberOfLogicalProcessors": 16, "MaxClockSpeed": 4201},
        "bios": {"Manufacturer": "American Megatrends Inc.", "SMBIOSBIOSVersion": "1813", "ReleaseDate": "20240301000000.000000+000"},
        "board": {"Manufacturer": "ASUSTeK COMPUTER INC.", "Product": "TUF GAMING B650-PLUS"},
        "os": {"Caption": "Microsoft Windows 11 Pro", "Version": "10.0.26100", "BuildNumber": "26100", "OSArchitecture": "64-bit"},
    }

    def test_summary_of_a_typical_desktop(self):
        hw = hardware_info.summarize(self.RAW, drives=[{"name": "Samsung 990 PRO", "health": "Healthy", "serial": "hidden"}], now=1.0)
        self.assertEqual([g["name"] for g in hw["gpus"]], ["NVIDIA GeForce RTX 4070"])
        self.assertEqual((hw["gpus"][0]["memory_bytes"], hw["gpus"][0]["vendor"], hw["gpus"][0]["driver_date"]),
                         (12884901888, "NVIDIA", "2024-11-01"))
        mem = hw["memory"]
        self.assertEqual((mem["total_bytes"], mem["slots_total"], mem["slots_used"], mem["type"], mem["speed_mts"]),
                         (34359738368, 4, 2, "DDR5", 4800))
        self.assertTrue(mem["below_rated"])
        self.assertFalse(mem["mixed_speeds"])
        self.assertEqual([m["slot"] for m in mem["modules"]], ["BANK 0 DIMM 1", "BANK 2 DIMM 1"])
        self.assertEqual([(a["name"], a["virtual"], a["kind"]) for a in hw["network"]],
                         [("Ethernet", False, "Ethernet"), ("vEthernet (WSL)", True, "Ethernet")])
        self.assertEqual(hw["firmware"]["bios_date"], "2024-03-01")
        self.assertEqual(hw["firmware"]["board"], "ASUSTeK COMPUTER INC. TUF GAMING B650-PLUS")
        self.assertNotIn("serial", hw["storage"][0])
        self.assertEqual(hw["collected_at"], 1.0)

    def test_junk_and_missing_values_are_left_out(self):
        hw = hardware_info.summarize({"cpu": {"Name": "To Be Filled By O.E.M."}, "mem": "bad", "gpus": [None, 3]}, now=0)
        self.assertIsNone(hw["cpu"]["name"])
        self.assertEqual((hw["gpus"], hw["memory"]["total_bytes"], hw["network"]), ([], None, []))
        self.assertEqual(hardware_info.summarize(None, now=0)["storage"], [])
        capped = hardware_info.gpus({"gpus": [{"Name": "AMD Radeon RX 7900 XT", "AdapterRAM": 4293918720}]})
        self.assertIsNone(capped[0]["memory_bytes"], "a 4 GB cap is not a real size")


from test_insights import InsightsCase  # noqa: E402


class FeedbackInbox(InsightsCase):
    def test_collector_stores_the_sender_edition(self):
        for edition in ("Public", "Dev", "Nonsense"):
            self.assertEqual(self.collector.post("/v1/event", json={"type": "feedback", "reason": "alarm:bug", "message": "m",
                                                                    "id": edition, "edition": edition}).status_code, 200)
        self.assertEqual(self.rows("SELECT edition FROM events ORDER BY id"), [("Public",), ("Dev",), (None,)])

    def test_feedback_item_reads_app_kind_and_edition(self):
        it = self.m.feedback_item((1, 5.0, "feedback", "sentinel:bug", "Fan frozen", "2.2.33", "Windows 11", None), "Public")
        self.assertEqual((it["app"], it["app_name"], it["kind"], it["edition"], it["edition_inferred"]),
                         ("sentinel", "PC Sentinel", "bug", "Public", True))
        un = self.m.feedback_item((2, 6.0, "uninstall", "too-heavy", "Uses too much RAM", None, None, "Public"), "Public")
        self.assertEqual((un["app"], un["kind"], un["reason"], un["edition_inferred"]), ("uninstall", "uninstall", "too-heavy", False))
        odd = self.m.feedback_item((3, 7.0, "feedback", "", "hi", None, None, None), "Dev")
        self.assertEqual((odd["app"], odd["kind"], odd["edition"]), ("unknown", "idea", "Dev"))

    def test_inbox_lists_every_app_newest_first_with_filters(self):
        now = time.time()
        self.add("feedback", now - 30, reason="alarm:idea", message="Snooze button")
        self.add("feedback", now - 20, reason="sentinel:bug", message="Fan doesn't spin")
        self.add("feedback", now - 10, reason="dock:love", message="Great dock")
        self.add("uninstall", now - 5, reason="other", message="Not needed")
        self.add("feedback", now, reason="sentinel:idea", message="")  # empty text is not a message
        self.add("install", now)
        d = self.dash.get("/api/feedback").json()
        self.assertEqual([i["message"] for i in d["items"]], ["Not needed", "Great dock", "Fan doesn't spin", "Snooze button"])
        self.assertEqual(d["all"], 4)
        self.assertEqual({a["app"]: a["count"] for a in d["apps"]}, {"uninstall": 1, "dock": 1, "sentinel": 1, "alarm": 1})
        self.assertEqual([i["message"] for i in self.dash.get("/api/feedback?app=sentinel").json()["items"]], ["Fan doesn't spin"])
        self.assertEqual(self.dash.get("/api/feedback?kind=love").json()["total"], 1)
        self.assertEqual(self.dash.get("/api/feedback?q=SNOOZE").json()["items"][0]["app"], "alarm")
        page = self.dash.get("/api/feedback?limit=1&offset=1").json()
        self.assertEqual((page["total"], [i["message"] for i in page["items"]]), (4, ["Great dock"]))


if __name__ == "__main__":
    unittest.main()
