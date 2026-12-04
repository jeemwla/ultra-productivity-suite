# UI motion guidelines

Tokens live in `ultra_dock/ui/tokens.css` (the `--motion-*` variables). Use a token for every duration, easing, scale, stagger and offset. A raw number in a transition or animation is a review comment.

## Sources

The rules below come from two short videos by Charles Liu (@charles.unemployed), which credit Raphael Salaja's userinterface.wiki, Disney's "The Illusion of Life" (Thomas and Johnston), Jon Yablonski's Laws of UX, and Emil Kowalski for the frequency-of-use rule. The values were taken from auto-generated captions, so a few are interpretations; those are marked.

## Values

| Token | Value | Use |
|---|---|---|
| dropdown min / max | 150 ms / 250 ms | Dropdowns, menus, popovers |
| standard | 200 ms (inside the dropdown range) | Small state changes, hover |
| exit factor | 0.8 | Exits run about 20% shorter than their entrance |
| stagger | 30 ms | Between list rows, and between details as they settle |
| enter easing | ease-out | Anything arriving |
| move easing | ease-in-out | Anything already on screen that moves ("ease and out" in the captions) |
| exit easing | ease-in | Anything leaving (mirror of enter) |
| press scale | 0.97 | Buttons while pressed |
| popover start scale | 0.95 | Popovers grow from 0.95 to 1 |
| knob stretch | 1.12 | A moving knob stretches 12% along its travel (the captions ran this into the previous tip) |

## Rules

1. Frequency of use decides how much motion something gets. Actions done many times a minute (typing, flipping a card, ticking a box, hover) get the shortest token or none. Rare moments (a first-run screen, a finished goal) can take more.
2. Reduced motion always wins. With `prefers-reduced-motion: reduce` (web) or `MediaQuery.disableAnimationsOf` (Flutter), durations go to zero. Nothing important may depend on seeing the motion.
3. Entrances ease out. On-screen movement eases in and out. No spring bounce on everyday UI transitions.
4. Popovers and menus open from their trigger and close back to it: set the transform origin to the trigger side. Do not grow from or fade into the center.
5. Bring the new state in while the old one leaves (overlap), instead of waiting for the old one to finish.
6. Move objects along arcs when they travel diagonally, rather than in a straight line.
7. Use a short pulse to confirm success, not a modal.
8. Use masks (clip-path, ClipRect) for reveals and color changes.
9. Swap icons with a crossfade plus a little scale and blur.
10. Gesture-driven motion follows the finger, then hands off to a velocity-based or spring simulation. Never run a fixed-duration tween under a hand (captions said "don't tween a handheld animation").
11. Past a drag boundary, resist with a rubber-band effect instead of a hard stop.
12. Shared elements that appear in two places keep one identity (a shared layout id, or a Hero tag in Flutter) so they move between states instead of popping.
13. No animation libraries without the owner's approval.

## Principles behind the rules

Disney's twelve principles as listed in the source: squash and stretch, anticipation, staging, pose to pose, follow through, slow in and slow out, arcs, secondary action, timing, exaggeration, solid drawing, appeal. In product UI most of these stay subtle: a 0.97 press is squash, a 30 ms stagger is follow through, ease-out is slow out.

UX laws named in the source: Fitts's law (bigger, closer hit targets), Hick's law (fewer choices decide faster), Miller's law (chunk information), Doherty threshold (respond within about 400 ms, and show progress when you can't), Postel's law (accept messy input, output clean), Jakob's law (work like the apps people already know).

## Review checklist

Copy into the pull request and tick each line.

- [ ] Every duration, easing, scale, stagger and offset comes from `ultra_dock/ui/tokens.css` (the `--motion-*` variables).
- [ ] Reduced motion: checked with the OS setting on; nothing is hidden or broken without motion.
- [ ] Frequency of use: high-frequency actions have the shortest token or none.
- [ ] Entrances ease out; on-screen moves ease in and out; no spring bounce on everyday transitions.
- [ ] Exits are about 20% shorter than entrances.
- [ ] Dropdowns, menus and popovers run 150 to 250 ms, start at 0.95 and open from their trigger.
- [ ] Pressed buttons scale to 0.97.
- [ ] Lists stagger by 30 ms, capped so long lists don't drag.
- [ ] Gesture-driven motion tracks the finger and settles with velocity; drag limits rubber-band.
- [ ] Shared elements keep one identity between states.
- [ ] No new animation dependency.
- [ ] Hit targets are large enough to click easily (Fitts), and response is under about 400 ms or shows progress (Doherty).
