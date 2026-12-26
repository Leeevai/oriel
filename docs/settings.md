# Settings

<!-- Written by `cargo xtask docs` from crates/oriel-core/src/settings.rs. -->

Change these on the settings page, with `oriel set KEY VALUE`, or in the settings
file while Oriel is not running. `oriel path settings` prints where that file is.
It has only what you changed. A value that is missing or wrong in it gets its default.

## General

Starting Oriel, and what is the same everywhere.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Open at login**<br>Start Oriel when you log in. | `general.launch_at_login` | Off | `on`, `off` |
| **Menu bar icon**<br>Show an icon with a menu in the menu bar or system tray. Without it, Oriel runs hidden. | `general.tray_icon` | Off | `on`, `off` |
| **Clock**<br>How times are written. | `general.clock` | Like the system | `auto` (Like the system), `24` (24 hours), `12` (12 hours) |
| **Dates**<br>How dates are written. | `general.dates` | Like the system | `auto` (Like the system), `day` (8 December), `month` (December 8) |
| **Numbers**<br>How numbers are written. You can always type them in any of these ways. | `general.numbers` | Like the system | `auto` (Like the system), `point` (1,234.5), `comma` (1.234,5), `space` (1 234,5), `apostrophe` (1’234.5) |
| **Haptic feedback**<br>Give a light tap on trackpads that can when the panel opens. Only on macOS. | `general.haptics` | On | `on`, `off` |
| **Daily update check**<br>Ask GitHub once a day for a newer Oriel, which puts a dot on the settings. Nothing about you is sent, and nothing is downloaded. | `general.look_for_updates` | Off | `on`, `off` |

## Appearance

Colours, shapes, type and motion.

Themes set several of these at once: Midnight, Artwork, Graphite, Snow, Paper, Ocean, Forest, Sunset, Grape, Rose, Neon, Contrast.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Background**<br>What is behind everything on the panel. Aurora is light in the colours of what is playing. | `appearance.background` | Aurora | `aurora` (Aurora), `artwork` (Blurred artwork), `gradient` (Gradient), `solid` (One colour) |
| **Background colour**<br>The colour of the panel, and the first colour of a gradient. | `appearance.background_color` | #000000 | a colour such as `#7c9cff` or `orange` |
| **Second colour**<br>The colour a gradient ends with, and the light of aurora while nothing plays. | `appearance.gradient_color` | #2b1b54 | a colour such as `#7c9cff` or `orange` |
| **Gradient direction**<br>The direction of the gradient. 180° goes from top to bottom. | `appearance.gradient_angle` | 180° | 0 to 360° |
| **Colour strength**<br>How strongly aurora and blurred artwork colour the background. | `appearance.artwork_strength` | 45% | 5 to 100% |
| **Opacity**<br>How solid the open panel is. The screen shines through below 100%. | `appearance.opacity` | 100% | 30 to 100% |
| **Accent**<br>Where the accent colour comes from. Artwork picks one that suits what is playing. | `appearance.accent_from` | Artwork | `artwork` (Artwork), `custom` (Own colour) |
| **Accent colour**<br>The accent colour while nothing plays. Once you change it, it is your own and always used. | `appearance.accent` | #7c9cff | a colour such as `#7c9cff` or `orange` |
| **Corner radius**<br>Radius of the bottom corners of the open panel. | `appearance.corner_radius` | 26 pt | 0 to 48 pt |
| **Corner smoothing**<br>How gradually corners bend. 0% gives plain quarter circles. | `appearance.corner_smoothing` | 60% | 0 to 100% |
| **Top curves**<br>Size of the curves that join the panel to the edge of the screen. | `appearance.flare` | 12 pt | 0 to 28 pt |
| **Border**<br>Visibility of the thin line around the open panel. | `appearance.border` | 15% | 0 to 100% |
| **Shadow**<br>Darkness of the shadow below the open panel. | `appearance.shadow` | 45% | 0 to 100% |
| **Glow**<br>A glow in the accent colour around the open panel. | `appearance.glow` | 0% | 0 to 100% |
| **Typeface**<br>The typeface. Inter comes with Oriel, others have to be installed. | `appearance.font` | Inter | an installed font family |
| **Text size**<br>Size of all text. | `appearance.font_size` | 100% | 80 to 140% |
| **Text contrast**<br>How clearly grey text and hints stand out. | `appearance.contrast` | 100% | 70 to 250% |
| **Icons**<br>How icons are drawn. | `appearance.icons` | Filled | `filled` (Filled), `outlined` (Outlined) |
| **Padding**<br>Space between the edge of the panel and what is on it. | `appearance.padding` | 18 pt | 8 to 32 pt |
| **Motion**<br>How things move. Off also saves a little energy. | `appearance.motion` | Smooth | `smooth` (Smooth), `snappy` (Snappy), `bouncy` (Bouncy), `off` (Off) |
| **Motion speed**<br>How fast things move. | `appearance.motion_speed` | 100% | 40 to 250% |
| **Opening**<br>How the panel opens. It shows you as soon as you choose something. | `appearance.opening` | Grow | `grow` (Grow), `drop` (Slide down), `zoom` (Zoom), `unfold` (Unfold), `fade` (Fade), `none` (None) |
| **Closing**<br>How the panel closes. It shows you as soon as you choose something. | `appearance.closing` | Shrink | `shrink` (Shrink), `lift` (Slide up), `zoom` (Zoom), `fold` (Fold), `fade` (Fade), `none` (None) |
| **Changing pages**<br>How one page makes room for another. | `appearance.turning` | Slide | `slide` (Slide), `push` (Push), `zoom` (Zoom), `fade` (Fade), `none` (None) |

## Panel

Where the panel is, how large it is and when it opens.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Shape**<br>The shape at the top of the screen. Automatic draws a notch, which hides behind a real one. | `panel.shape` | Automatic | `auto` (Automatic), `notch` (Notch), `island` (Island) |
| **Screen**<br>The screen to be on. It can also go along to the one with the window you use. | `panel.screen` | Main screen | the name of a screen, or `active` (Where I work) |
| **Width**<br>Width of the open panel. | `panel.width` | 540 pt | 280 to 900 pt |
| **Height**<br>Height of the pages. Pages with lists show more rows. | `panel.height` | 100% | 80 to 180% |

### Without a notch

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Position**<br>Place along the top of screens without a notch. 50% is the middle. | `panel.position` | 50% | 0 to 100% |
| **Closed width**<br>Width of the closed shape on screens without a notch. | `panel.idle_width` | 190 pt | 40 to 400 pt |
| **Closed height**<br>Height of the closed shape on screens without a notch. | `panel.idle_height` | 30 pt | 16 to 60 pt |
| **Hide when idle**<br>Hide the closed shape while there is nothing but the time to show in it. | `panel.hide_idle` | Off | `on`, `off` |
| **Island distance**<br>Distance between an island and the top of the screen. | `panel.gap` | 6 pt | 0 to 60 pt |

### Around the notch

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Extra width**<br>Make the closed shape wider than the real notch. Only on macOS. | `panel.extra_width` | 0 pt | 0 to 60 pt |
| **Extra height**<br>Make the closed shape taller than the real notch. Only on macOS. | `panel.extra_height` | 0 pt | 0 to 30 pt |

### On the closed shape

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Left when closed**<br>What the closed shape shows at the left, besides music and timers. | `panel.closed_left` | None | any of `time` (Time), `date` (Date), `event` (Next event), `battery` (Battery), `cpu` (CPU), `memory` (Memory), `gpu` (GPU), `temperature` (Temperature), `load` (Load), `network` (Network), `disk` (Disk), `disk_speed` (Disk speed), `power` (Power) |
| **Right when closed**<br>What the closed shape shows at the right. | `panel.closed_right` | None | any of `time` (Time), `date` (Date), `event` (Next event), `battery` (Battery), `cpu` (CPU), `memory` (Memory), `gpu` (GPU), `temperature` (Temperature), `load` (Load), `network` (Network), `disk` (Disk), `disk_speed` (Disk speed), `power` (Power) |

### Opening and closing

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Open with**<br>What opens the panel. | `panel.open_on` | Pointing at it | `hover` (Pointing at it), `click` (A click) |
| **Opening delay**<br>How long to point at the closed shape until it opens. A pointer that only passes does not open it. | `panel.open_delay` | 90 ms | 0 to 1500 ms |
| **Closing delay**<br>How long the panel stays open after the pointer left it. | `panel.close_delay` | 350 ms | 0 to 3000 ms |
| **Hide in full screen**<br>Stay out of the way of apps that fill the screen. | `panel.hide_fullscreen` | On | `on`, `off` |

### Pages

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Pages**<br>The pages of the panel, in the order of their icons. | `panel.pages` | Home, Shelf, Clipboard, Launcher, Calendar, Notes, Stats, Timers, Counters, Translate, Mirror | any of `home` (Home), `shelf` (Shelf), `clipboard` (Clipboard), `launcher` (Launcher), `calendar` (Calendar), `notes` (Notes), `stats` (Stats), `timers` (Timers), `counters` (Counters), `translate` (Translate), `mirror` (Mirror) |
| **Pinned pages**<br>Pages that come first and always keep their icon. A right click on an icon pins it, too. | `panel.pinned` | None | any of `home` (Home), `shelf` (Shelf), `clipboard` (Clipboard), `launcher` (Launcher), `calendar` (Calendar), `notes` (Notes), `stats` (Stats), `timers` (Timers), `counters` (Counters), `translate` (Translate), `mirror` (Mirror) |
| **Page icons**<br>Where the icons are on a screen with a notch. There is room for more of them below it. Automatic puts them there when fewer than six fit beside it. | `panel.icons` | Automatic | `auto` (Automatic), `beside` (Beside the notch), `below` (Below the notch) |
| **Opens with**<br>The page the panel opens with. What a shortcut shows does not stay. | `panel.first_page` | The last one | `last` (The last one), `first` (The first one) |
| **Swipe between pages**<br>Swipe sideways to go to the next page. | `panel.swipe` | On | `on`, `off` |
| **Show the time**<br>Show the time at the top of the panel. | `panel.show_clock` | Off | `on`, `off` |
| **Show the battery**<br>Show the charge of the battery at the top of the panel. | `panel.show_battery` | On | `on`, `off` |

### Notices

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Announce the charger**<br>Show the charge for a moment when the charger comes or goes. | `panel.announce_power` | On | `on`, `off` |
| **Announce the volume**<br>Show the volume when it changes, and the name of the device when the sound moves to another one. | `panel.announce_volume` | Off | `on`, `off` |
| **Low battery**<br>Say so when only this much is left in the battery, in full screen as well. | `panel.low_battery` | 20% | 0 (off) to 50% |
| **Very low battery**<br>Say so once more when only this much is left. | `panel.very_low_battery` | 10% | 0 (off) to 50% |

## Player

What is playing, whichever app it comes from.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Player**<br>Show what is playing. | `player.enabled` | On | `on`, `off` |
| **When nothing plays**<br>What the home page shows while nothing plays. | `player.idle` | The time | `clock` (The time), `hands` (A clock with hands), `player` (An empty player) |
| **Artwork when closed**<br>Show the artwork beside the closed shape. | `player.closed_artwork` | On | `on`, `off` |
| **Title when closed**<br>Show the title beside the closed shape. | `player.closed_title` | Off | `on`, `off` |
| **Visualizer**<br>The moving picture beside the closed shape. It follows the music only in time, not in sound. | `player.visualizer` | Bars | `bars` (Bars), `mirror` (Mirrored bars), `wave` (Wave), `dots` (Dots), `rings` (Rings), `off` (None) |
| **On the home page**<br>The same behind the player on the home page. | `player.home_visualizer` | None | `bars` (Bars), `mirror` (Mirrored bars), `wave` (Wave), `dots` (Dots), `rings` (Rings), `off` (None) |
| **Visualizer colour**<br>Colour of the visualizer. | `player.visualizer_tint` | Accent colour | `accent` (Accent colour), `text` (Text colour), `rainbow` (Rainbow) |
| **Visualizer speed**<br>How often the visualizer moves. Lower saves energy. | `player.visualizer_rate` | 12 fps | 4 to 30 fps |
| **Announce tracks**<br>Show the title for a moment when the track changes. | `player.announce` | On | `on`, `off` |
| **Announcement time**<br>How long a new track is shown. | `player.announce_seconds` | 2.5 s | 1 to 10 s |
| **Artwork shape**<br>The shape of the artwork. | `player.artwork_shape` | Rounded | `rounded` (Rounded), `square` (Square), `circle` (Circle) |
| **Artwork glow**<br>Let the artwork light up what is around it. | `player.artwork_glow` | 35% | 0 to 100% |
| **Progress**<br>How the position in a track is drawn. | `player.progress` | Bar | `bar` (Bar), `line` (Thin line), `wave` (Wave), `blocks` (Blocks) |
| **Progress colour**<br>Colour of the progress bar. | `player.progress_tint` | Text colour | `accent` (Accent colour), `text` (Text colour), `rainbow` (Rainbow) |
| **End time**<br>The time shown at the end of the progress bar. | `player.end_time` | Time left | `remaining` (Time left), `total` (Length) |
| **Jump buttons**<br>Show buttons that jump back and forward in the track. | `player.seek_buttons` | Off | `on`, `off` |
| **Jump by**<br>How far those buttons jump. | `player.seek_seconds` | 10 s | 5 to 60 s |
| **Scroll long titles**<br>Move titles that are too long instead of cutting them off. | `player.scroll_titles` | On | `on`, `off` |
| **Ignored apps**<br>Apps whose playback is not shown, by name. | `player.ignore_apps` | None | texts separated by commas |

## Clipboard

Everything you copy.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Clipboard history**<br>Remember what you copy. | `clipboard.enabled` | On | `on`, `off` |
| **Keep**<br>How long copied things are kept. | `clipboard.keep` | Until the computer restarts | `session` (Until Oriel quits), `boot` (Until the computer restarts), `forever` (Until deleted) |
| **Limit**<br>The most things to keep besides pinned ones. Older ones go once you leave the settings. | `clipboard.limit` | No limit | 0 (no limit) to 10000 |
| **Pictures**<br>Remember copied pictures. | `clipboard.images` | On | `on`, `off` |
| **Files**<br>Remember copied files. | `clipboard.files` | On | `on`, `off` |
| **Skip passwords**<br>Skip what password managers mark as secret. | `clipboard.skip_secrets` | On | `on`, `off` |
| **Ignored apps**<br>Apps whose copies are not remembered, by name. | `clipboard.ignore_apps` | None | texts separated by commas |
| **Pinned first**<br>List pinned things first. | `clipboard.pinned_first` | On | `on`, `off` |
| **Show the app**<br>Show which app something was copied from. | `clipboard.show_source` | On | `on`, `off` |
| **Announce copies**<br>Show for a moment what you just copied. | `clipboard.announce` | Off | `on`, `off` |
| **Plain text**<br>Copy text without its formatting when you pick it from the history. | `clipboard.plain_text` | Off | `on`, `off` |

## Stats

What the computer is doing.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Stats**<br>Measure what can be seen. Nothing is measured while the panel is closed, unless you put it on the closed shape. | `stats.enabled` | On | `on`, `off` |
| **Interval**<br>Time between two measurements. | `stats.interval` | 2 s | 0.5 to 30 s |
| **Interval when closed**<br>Time between two measurements for the closed shape. More saves energy. | `stats.closed_interval` | 5 s | 1 to 60 s |
| **Graph length**<br>Number of measurements in a graph. | `stats.history` | 60 | 20 to 300 |
| **On the home page**<br>What to show beside the player on the home page. | `stats.home` | CPU, Memory, Disk | any of `cpu` (CPU), `memory` (Memory), `disk` (Disk), `disk_speed` (Disk speed), `network` (Network), `gpu` (GPU), `battery` (Battery), `power` (Power), `health` (Battery health), `temperature` (Temperature), `load` (Load), `swap` (Swap), `traffic` (Total traffic), `address` (IP address), `uptime` (Uptime) |
| **Home page style**<br>How it is drawn there. | `stats.home_style` | Bars | `bars` (Bars), `rings` (Rings), `graphs` (Graphs), `numbers` (Numbers) |
| **On the stats page**<br>What to show on the stats page. | `stats.page` | CPU, Memory, Disk, Disk speed, Network, GPU, Battery, Power, Battery health, Temperature, Load, Swap, Total traffic, IP address, Uptime | any of `cpu` (CPU), `memory` (Memory), `disk` (Disk), `disk_speed` (Disk speed), `network` (Network), `gpu` (GPU), `battery` (Battery), `power` (Power), `health` (Battery health), `temperature` (Temperature), `load` (Load), `swap` (Swap), `traffic` (Total traffic), `address` (IP address), `uptime` (Uptime) |
| **Graphs**<br>How graphs are drawn. | `stats.graph` | Filled curve | `area` (Filled curve), `line` (Curve), `bars` (Bars), `dots` (Dots) |
| **Busiest apps**<br>List the apps that use the most. | `stats.processes` | On | `on`, `off` |
| **Temperature**<br>The unit of temperatures. | `stats.temperature` | Celsius | `celsius` (Celsius), `fahrenheit` (Fahrenheit) |
| **Warn above**<br>Use a warning colour above this share. | `stats.warn_above` | 85% | 50 to 100% |
| **CPU colour**<br>Colour of the CPU. | `stats.cpu_color` | #ff9f0a | a colour such as `#7c9cff` or `orange` |
| **Memory colour**<br>Colour of the memory. | `stats.memory_color` | #3d9bff | a colour such as `#7c9cff` or `orange` |
| **Disk colour**<br>Colour of the disk. | `stats.disk_color` | #bf5af2 | a colour such as `#7c9cff` or `orange` |
| **Network colour**<br>Colour of the network. | `stats.network_color` | #30d158 | a colour such as `#7c9cff` or `orange` |
| **GPU colour**<br>Colour of the graphics processor. | `stats.gpu_color` | #ff375f | a colour such as `#7c9cff` or `orange` |

## Shelf

Files you put aside for a while.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Shelf**<br>Keep files on the shelf by dropping them on the panel. | `shelf.enabled` | On | `on`, `off` |
| **Limit**<br>The most files to keep. The oldest one makes room for a new one. | `shelf.limit` | 50 | 1 to 500 |
| **Keep between starts**<br>Leave the files on the shelf when Oriel or the computer starts again. | `shelf.keep` | On | `on`, `off` |
| **Open for dragged files**<br>Open the panel when you drag files to it. | `shelf.open_on_drag` | On | `on`, `off` |
| **Clear after use**<br>Take files off the shelf once they were shared or dragged out. | `shelf.clear_after_use` | Off | `on`, `off` |
| **Show the number**<br>Show the number of files beside the closed shape. | `shelf.badge` | On | `on`, `off` |

## Launcher

Finding and opening applications, links and everything else by typing.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Launcher**<br>Find applications by a few letters of their names. | `launcher.enabled` | On | `on`, `off` |
| **Just type**<br>Start the launcher when you type while the panel is open. | `launcher.types` | On | `on`, `off` |
| **Calculate and convert**<br>Work out calculations such as 80 + 10%, and amounts such as 10 km in miles. | `launcher.calculate` | On | `on`, `off` |
| **Search the web with**<br>Where everything else is searched. It opens in your browser. | `launcher.engine` | Google | `google` (Google), `duckduckgo` (DuckDuckGo), `bing` (Bing), `brave` (Brave), `ecosia` (Ecosia), `startpage` (Startpage), `qwant` (Qwant), `kagi` (Kagi), `perplexity` (Perplexity), `wikipedia` (Wikipedia), `none` (Nothing) |
| **Bookmarks**<br>Links with their names, such as Mail mail.example.org. With %s in a link, its name starts a search there. | `launcher.bookmarks` | None | texts separated by commas |
| **Pinned applications**<br>Applications that always come first. | `launcher.pinned` | None | texts separated by commas |
| **Size of the icons**<br>How large the icons of applications are. | `launcher.icons` | 40 pt | 28 to 64 pt |
| **Show names**<br>Write the names of applications below their icons. | `launcher.names` | On | `on`, `off` |

## Calendar

A month at a glance, and what happens on its days.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Calendar**<br>Show a calendar on a page. | `calendar.enabled` | On | `on`, `off` |
| **Calendar of this Mac**<br>Show the events of the calendar app that comes with macOS. The system asks you first. Only on macOS. | `calendar.system` | Off | `on`, `off` |
| **Calendar links**<br>Links to calendars, which most online calendars have in their settings, or files that end in .ics. | `calendar.links` | None | texts separated by commas |
| **Read links every**<br>How often links are read again. | `calendar.refresh` | 30 min | 5 to 720 min |
| **Remind me before**<br>Say it before something begins. At 0, nothing is said. | `calendar.remind` | 5 min | 0 to 60 min |
| **Sound**<br>Play a sound with the reminder. | `calendar.sound` | Off | `on`, `off` |
| **Weeks begin on**<br>The day on which weeks begin. | `calendar.week_start` | As the system has it | `auto` (As the system has it), `monday` (Monday), `saturday` (Saturday), `sunday` (Sunday) |
| **Numbers of weeks**<br>Show the numbers of the weeks in the year. | `calendar.week_numbers` | Off | `on`, `off` |

## Notes

Notes, which are text files in a folder.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Notes**<br>Write things down on a page. | `notes.enabled` | On | `on`, `off` |
| **Folder**<br>The folder they are in, such as ~/Documents/Notes. Empty for a folder of Oriel. | `notes.folder` | None | text |
| **Size of the text**<br>How large the text is. | `notes.size` | 13 pt | 10 to 22 pt |
| **Show Markdown**<br>Show what Markdown stands for, such as `#`, `- [ ]` and `**`. The files stay plain text. | `notes.marks` | On | `on`, `off` |
| **Count words**<br>Show how many words a note has. | `notes.words` | On | `on`, `off` |

## Timers

Counting down, counting up, and working in rounds.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Timers**<br>Keep countdowns, a stopwatch and rounds of work on a page. | `timers.enabled` | On | `on`, `off` |
| **Quick countdowns**<br>The countdowns that start with one click, such as 5 min or Tea 4 min. | `timers.quick` | 1 min, 3 min, 5 min, 10 min, 15 min, 20 min, 30 min, 1 h | texts separated by commas |
| **Show the time left**<br>Show what is left of the next one beside the closed shape. | `timers.closed` | On | `on`, `off` |
| **Sound**<br>Play a sound when a countdown, a round or a break is over. | `timers.sound` | On | `on`, `off` |
| **Work**<br>How long a round of work is. | `timers.work` | 25 min | 1 to 120 min |
| **Short break**<br>How long the break after a round is. | `timers.pause` | 5 min | 1 to 60 min |
| **Long break**<br>How long the break after several rounds is. | `timers.long_pause` | 15 min | 1 to 90 min |
| **Rounds**<br>How many rounds there are until a long break. | `timers.rounds` | 4 | 1 to 8 |
| **Go on by itself**<br>Start the next round or break right away. Otherwise it waits for a click. | `timers.goes_on` | On | `on`, `off` |

## Counters

Counting things such as glasses of water, and the days until something.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Counters**<br>Keep counters and dates on a page. | `counters.enabled` | On | `on`, `off` |
| **A new day begins at**<br>When counters begin with 0 again. Until then, the night belongs to the day before. | `counters.new_day` | Midnight | 0 (midnight) to 6 am |
| **Remind me after**<br>Say how much is left of a goal when nothing was counted for so long. | `counters.remind` | Never | 0 (never) to 6 h |

## Translate

Text in other languages. On macOS, nothing has to leave the computer for it.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Translate**<br>Translate text on a page. | `translate.enabled` | On | `on`, `off` |
| **Translate into**<br>The language that text is translated into. | `translate.to` | Your language | `auto` (Your language), `ar` (Arabic), `az` (Azerbaijani), `eu` (Basque), `bn` (Bengali), `bg` (Bulgarian), `ca` (Catalan), `zh` (Chinese, simplified), `zh-TW` (Chinese, traditional), `cs` (Czech), `da` (Danish), `nl` (Dutch), `en` (English), `eo` (Esperanto), `et` (Estonian), `fi` (Finnish), `fr` (French), `gl` (Galician), `de` (German), `el` (Greek), `he` (Hebrew), `hi` (Hindi), `hu` (Hungarian), `id` (Indonesian), `ga` (Irish), `it` (Italian), `ja` (Japanese), `ko` (Korean), `lv` (Latvian), `lt` (Lithuanian), `ms` (Malay), `nb` (Norwegian), `fa` (Persian), `pl` (Polish), `pt` (Portuguese), `ro` (Romanian), `ru` (Russian), `sk` (Slovak), `sl` (Slovenian), `es` (Spanish), `sv` (Swedish), `tl` (Tagalog), `th` (Thai), `tr` (Turkish), `uk` (Ukrainian), `ur` (Urdu), `vi` (Vietnamese) |
| **Otherwise into**<br>What text is translated into if it is in the first language already. | `translate.second` | Automatic | `auto` (Automatic), `ar` (Arabic), `az` (Azerbaijani), `eu` (Basque), `bn` (Bengali), `bg` (Bulgarian), `ca` (Catalan), `zh` (Chinese, simplified), `zh-TW` (Chinese, traditional), `cs` (Czech), `da` (Danish), `nl` (Dutch), `en` (English), `eo` (Esperanto), `et` (Estonian), `fi` (Finnish), `fr` (French), `gl` (Galician), `de` (German), `el` (Greek), `he` (Hebrew), `hi` (Hindi), `hu` (Hungarian), `id` (Indonesian), `ga` (Irish), `it` (Italian), `ja` (Japanese), `ko` (Korean), `lv` (Latvian), `lt` (Lithuanian), `ms` (Malay), `nb` (Norwegian), `fa` (Persian), `pl` (Polish), `pt` (Portuguese), `ro` (Romanian), `ru` (Russian), `sk` (Slovak), `sl` (Slovenian), `es` (Spanish), `sv` (Swedish), `tl` (Tagalog), `th` (Thai), `tr` (Turkish), `uk` (Ukrainian), `ur` (Urdu), `vi` (Vietnamese) |
| **Server**<br>The address of a server with LibreTranslate that translates instead of macOS. Everything on the page is sent to it. | `translate.server` | None | text |
| **Key for the server**<br>The key for the server, if it wants one. | `translate.key` | None | text |
| **Size of the text**<br>How large the text is. Long texts are a bit smaller. | `translate.size` | 15 pt | 10 to 24 pt |

## Mirror

Yourself, as the camera sees you.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Mirror**<br>Look at yourself on a page. The camera is only on while you do. | `mirror.enabled` | On | `on`, `off` |
| **Turn on by itself**<br>Turn the camera on when the page opens. Otherwise, it waits for a click. | `mirror.starts` | Off | `on`, `off` |
| **Swap left and right**<br>Show you as mirrors do. Otherwise, you look as you do to others. | `mirror.flipped` | On | `on`, `off` |
| **Shape**<br>The outline of the picture. | `mirror.shape` | All of the page | `wide` (All of the page), `photo` (A photo), `round` (Round) |
| **Closer**<br>How close you are. | `mirror.zoom` | 1 x | 1 to 3 x |
| **Camera**<br>The name of the camera, if there are several. Empty for the one that the system suggests. | `mirror.camera` | None | text |

## Shortcuts

Keys that work in every app.

| Setting | Key | Default | Values |
| --- | --- | --- | --- |
| **Open the panel**<br>Open or close the panel. What you type then finds apps, or calculates. | `shortcuts.toggle` | Ctrl+Shift+O on a Mac, Super+Alt+O elsewhere | keys such as `Ctrl+Shift+F5` |
| **Open the clipboard**<br>Open the clipboard history. | `shortcuts.clipboard` | Ctrl+Shift+V on a Mac, Super+Alt+V elsewhere | keys such as `Ctrl+Shift+F5` |
| **Open the launcher**<br>Open the launcher. | `shortcuts.launcher` | None | keys such as `Ctrl+Shift+F5` |
| **Translate copied text**<br>Translate what was copied last. | `shortcuts.translate` | None | keys such as `Ctrl+Shift+F5` |
| **Open the notes**<br>Open the notes. | `shortcuts.notes` | None | keys such as `Ctrl+Shift+F5` |
| **Open the calendar**<br>Open the calendar. | `shortcuts.calendar` | None | keys such as `Ctrl+Shift+F5` |
| **Open the timers**<br>Open the timers. | `shortcuts.timers` | None | keys such as `Ctrl+Shift+F5` |
| **Open the counters**<br>Open the counters. | `shortcuts.counters` | None | keys such as `Ctrl+Shift+F5` |
| **Open the shelf**<br>Open the shelf. | `shortcuts.shelf` | None | keys such as `Ctrl+Shift+F5` |
| **Open the stats**<br>Open the stats. | `shortcuts.stats` | None | keys such as `Ctrl+Shift+F5` |
| **Open the mirror**<br>Open the mirror. | `shortcuts.mirror` | None | keys such as `Ctrl+Shift+F5` |
| **Hide Oriel**<br>Hide Oriel, or show it again. | `shortcuts.hide` | None | keys such as `Ctrl+Shift+F5` |
| **Play or pause**<br>Play or pause. | `shortcuts.play_pause` | None | keys such as `Ctrl+Shift+F5` |
| **Next track**<br>Go to the next track. | `shortcuts.next` | None | keys such as `Ctrl+Shift+F5` |
| **Previous track**<br>Go to the previous track. | `shortcuts.previous` | None | keys such as `Ctrl+Shift+F5` |
