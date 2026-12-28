**Settings**
================

**Settings** in the main menu has one page per topic. The pages of the
**Channel** group apply to the channel picked at the top of the side menu;
those of the **System** group apply to the whole server. The search box finds
a page by what it holds, and a dot marks pages with unsaved changes. One save
bar saves every page's changes together.

## Channel

| Page | What it holds | Who sees it |
|---|---|---|
| **General** | Name, time zone and the optional outside preview address. | Everyone (only admins change it) |
| **Programming** | What the channel plays (daily playlist or a folder), when its day starts and how long it is, the endless playlist, the filler and its shuffle, and the sync with the clock. See [Folder mode](folder_mode.md). | Admins |
| **Output** | The main output (HLS, a stream, NDI or an SDI/HDMI card), its video and audio encoding, adaptive HLS versions, and the extra outputs. See [Output modes](output.md). | Admins |
| **Audio** | Volume, loudness normalization, compressor, pauses, and the warning about silence. | Admins |
| **Ad breaks (SCTE-35)** | Whether breaks are marked, their pre-roll, shortest and longest break and PID, and the breaks coming up. See [Ad breaks](ad_breaks.md). | Admins |
| **Recording** | Recording what goes on air, its files and how long they are kept. | Admins |
| **Media** | Which video types the storage plays, which other files it lists, and converting uploaded videos to the output format. See [Converting uploaded videos](uploads.md). | Admins |
| **S3 storage** | Keeping the storage the same as a folder of an S3 bucket. See [S3 storage](s3_storage.md). | Admins |
| **Alerts** | E-mail and phone (push) alerts about log errors. See [Notifications](notifications.md). | Admins |
| **Log** | The channel's log, live; admins also choose how much the media engine and the sources write, and which messages are left out. The texts left out by default are the H.264 decoder's (libav) messages about damaged pictures, which it hides itself. | Everyone with the Log page |
| **External control** | One tab each for the keys and commands of lives, graphics and SCTE-35 breaks, and the external task run on every clip change. See [API](api.md) and [External tasks](external_tasks.md). | Admins |

The graphics (logo, templates, data sources, guide logo, subtitles) are set
in the **Graphics** tab of the main menu; see [Logo and graphics](logo.md).

## System

| Page | What it holds | Who sees it |
|---|---|---|
| **Channels** | The channels of the server: a new channel, the folders of the channel picked (media, playlists, public HLS), and deleting it. | Global admins |
| **Users** | Who can sign in, their role, channels and pages. Everyone can change their own password and e-mail here. | Everyone |
| **Activity** | Who did what: changes, sign-ins and external commands, for 180 days. | Global admins |
| **Server and e-mail** | Restarting NoAr, the mail server (SMTP) and the push server shared by every channel. | Global admins |
| **Updates** | The running version, new versions and installing them. See [Docker › Updates](docker.md#updates). | Global admins |

Some changes only apply when the playout starts again. On the pages that say
**Saving this page restarts the playout**, saving while the channel is on air
restarts it at once; on the others, a change that needs a restart offers one.

Older addresses still open: `/configure/playlist` and `/configure/advanced`
open **Programming**.
