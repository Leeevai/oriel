# Performance targets

Oriel runs all day, so staying cheap is a hard requirement. These are targets.
The app does not exist yet, so none of them has been measured.

| Resource | Collapsed | Expanded |
| --- | --- | --- |
| CPU, share of one core | under 0.5% | under 5% |
| Memory, every process together | under 40 MB | under 60 MB |

## How

- Media changes arrive as notifications, and the position is interpolated.
- Statistics are only sampled while something shows them, on a thread that
  lets its instruments go when they close. The battery is read every thirty
  seconds, and the clipboard's change count every three quarters of one.
- Nothing is sampled while the computer sleeps or is locked.
- A frame is only drawn when something changed.
- The window shrinks to the notch while collapsed, and large buffers are freed.
- Timers allow some slack, so the system can group wakeups.
