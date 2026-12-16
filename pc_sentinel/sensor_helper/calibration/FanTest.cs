// Separate, interactive, elevated utility. The sensor service stays read-only.
// No arguments, HTTP listener, settings files or user-supplied control values.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Threading;
using System.Windows.Forms;
using LibreHardwareMonitor.Hardware;

internal static class FanTest {
    // LHM switches mode before assigning its new software value. Never seed it with zero.
    sealed class Defaults : ISettings {
        public bool Contains(string key) { return false; }
        public string GetValue(string key,string fallback) { return key.EndsWith("/value",StringComparison.Ordinal) ? "100" : fallback; }
        public void SetValue(string key,string value) { }
        public void Remove(string key) { }
    }
    sealed class Pair {
        public IHardware Board;
        public ISensor Speed, Setting;
        public override string ToString() { return Speed.Name + "   (" + Math.Round(Speed.Value.GetValueOrDefault()) + " RPM)"; }
    }
    static bool Conflict() {
        foreach (string name in new[]{"FanControl","FanControl.Service","SIV","EasyTuneEngineService","GCC"})
            if (Process.GetProcessesByName(name).Length>0) return true;
        return false;
    }
    static List<Pair> Find(Computer pc) {
        var pairs=new List<Pair>();
        foreach(var board in pc.Hardware.SelectMany(h=>h.SubHardware)) {
            if (!String.Equals(board.Identifier.ToString(),"/lpc/it8696e/0",StringComparison.OrdinalIgnoreCase)) continue;
            board.Update();
            foreach(var fan in board.Sensors.Where(s=>s.SensorType==SensorType.Fan && s.Value>0)) {
                var ctl=board.Sensors.FirstOrDefault(s=>s.SensorType==SensorType.Control && s.Index==fan.Index);
                if (ctl==null || ctl.Control==null || !(ctl.Value>0 && ctl.Value<100) || fan.Index<0 || fan.Index>15) continue;
                if (ctl.Control.MaxSoftwareValue!=100 || ctl.Control.SoftwareValue!=100 || ctl.Control.ControlMode==ControlMode.Software) continue;
                if (fan.Name.ToLowerInvariant().Contains("pump") || ctl.Name.ToLowerInvariant().Contains("pump")) continue;
                pairs.Add(new Pair{Board=board, Speed=fan, Setting=ctl});
            }
        }
        return pairs;
    }
    static int Run(List<Pair> fans) {
        int result=0;
        using(var form=new Form { Text="PC Sentinel | Calibrate fans", Width=515, Height=330, StartPosition=FormStartPosition.CenterScreen,MaximizeBox=false,FormBorderStyle=FormBorderStyle.FixedDialog,AutoScaleMode=AutoScaleMode.Dpi })
        using(var timer=new System.Windows.Forms.Timer { Interval=1000 }) {
            var info=new Label { Left=20,Top=18,Width=455,Height=65,Text="Choose one known motherboard fan. It will run at full speed for up to 15 seconds, then return to its previous controller. Do not select a pump or an unknown connection." };
            var list=new ComboBox { Left=20,Top=85,Width=450,DropDownStyle=ComboBoxStyle.DropDownList };
            foreach(var fan in fans)list.Items.Add(fan);
            var check=new CheckBox { Left=20,Top=119,Width=450,Height=32,Text="I know this is a fan, not a pump. Other fan controllers are closed." };
            var start=new Button {Left=20,Top=211,Width=185,Height=36,Enabled=false,Text="Start full-speed test"};
            var cancel=new Button {Left=315,Top=211,Width=155,Height=36,Text="Cancel"};
            var text=new Label {Left=20,Top=157,Width=450,Height=48,Text="No changes will be made until you select Start."};
            form.Controls.AddRange(new System.Windows.Forms.Control[]{info,list,check,start,cancel,text});
            form.CancelButton=cancel;
            Pair active=null;
            var samples=new List<int>();var time=new Stopwatch();
            Action restore=()=>{
                timer.Stop();
                if(active==null)return;
                var pair=active;
                pair.Setting.Control.SetDefault();
                active=null;
                pair.Board.Update();
                if (!(pair.Setting.Value>=0 && pair.Setting.Value<100)) result=3;
            };
            Action finish=()=>{restore();form.Close();};
            cancel.Click+=(s,e)=>{result=0;finish();};
            form.FormClosing+=(s,e)=>restore();
            check.CheckedChanged+=(s,e)=>start.Enabled=check.Checked && list.SelectedIndex>=0 && active==null;
            list.SelectedIndexChanged+=(s,e)=>{check.Checked=false;start.Enabled=false;};
            start.Click+=(s,e)=>{
                var pair=list.SelectedItem as Pair;
                if(pair==null || !check.Checked || active!=null)return;
                pair.Board.Update();
                if(Conflict() || !(pair.Speed.Value>0 && pair.Setting.Value>0 && pair.Setting.Value<100)) {result=2;form.Close();return;}
                list.Enabled=check.Enabled=start.Enabled=false;cancel.Text="Stop and restore";
                active=pair;time.Start();
                pair.Setting.Control.SetSoftware(100);
                text.Text="Starting fan. Waiting for the speed to settle…";
                timer.Start();
            };
            timer.Tick+=(s,e)=>{
                if(active==null)return;
                if(time.Elapsed.TotalSeconds>=15 || Conflict()){result=4;finish();return;}
                active.Board.Update();
                float? speed=active.Speed.Value;
                if(!(speed>0 && speed<60000)){result=4;finish();return;}
                int rpm=(int)Math.Round(speed.Value);
                text.Text=String.Format("{0}: {1} RPM    •    {2} seconds",active.Speed.Name,rpm,(int)time.Elapsed.TotalSeconds);
                if(active.Setting.Value!=100 || time.Elapsed.TotalSeconds<3){samples.Clear();return;}
                samples.Add(rpm);if(samples.Count>5)samples.RemoveAt(0);
                if(samples.Count==5){
                    int median=samples.OrderBy(v=>v).ElementAt(2);
                    if(samples.Max()-samples.Min()<=median*.05){
                        result=((active.Speed.Index+1)<<16)|median;finish();
                    }
                }
            };
            try {form.ShowDialog();} finally {restore();}
        }
        return result;
    }
    [STAThread] public static int Main(){
        Application.SetUnhandledExceptionMode(UnhandledExceptionMode.ThrowException);
        Application.EnableVisualStyles();
        try {
            bool created;
            using(var gate=new Mutex(true,@"Global\PCSentinelFanCalibration",out created)){
                if(!created||Conflict())return 2;
                var pc=new Computer(new Defaults()){IsMotherboardEnabled=true};
                try {pc.Open();var fans=Find(pc);return fans.Count==0?1:Run(fans);}
                finally {pc.Close();}
            }
        }catch(Exception){return 5;}
    }
}
