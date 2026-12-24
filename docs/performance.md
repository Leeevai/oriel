# Performance budget

Oriel runs all day in the background, so staying cheap is a hard
requirement, not a nice-to-have.

## Budgets

| Resource | Budget while idle | Budget while expanded |
| --- | --- | --- |
| CPU | under 0.5% of one core | under 5% of one core |
| Memory (Rust process) | under 30 MB resident | under 40 MB resident |
| Timers | none faster than 2 s | none faster than 1 s |
| Network | none | none |

## How the budgets are kept

- **Event-driven media.** Now-playing changes arrive as notifications; the
  elapsed time shown in the UI is interpolated locally from the last
  known position and timestamp instead of being polled.
- **Cheap clipboard watching.** The clipboard change counter is read on
  a slow timer; content is only read when the counter changes.
- **Sampled stats.** CPU, memory, network and battery are sampled at a
  user-configurable interval (2 s by default) into small ring buffers.
  Expensive readings (disks, processes) are refreshed far less often and
  only while the panel that shows them is open.
- **Idle UI.** When the notch is collapsed and nothing is playing, no
  animation runs and no frame is rendered.
- **Small window.** The window is shrunk to the notch while collapsed, so
  the compositor has almost nothing to draw.
