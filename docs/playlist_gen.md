**Playlist generation**
================

**Generate**, in the playlist of the **Player**, fills the day open in the
playlist, as a draft you review before saving:

- **Pick folders** fills the whole day from what you tick, or from the whole
  storage. An open folder lists its subfolders, its videos and its assembled
  programs (`.program`): tick a whole folder, or single files in it.
  **File or program** adds them through the storage picker too.
- **Build by time** fills the day block by block: each block has its start,
  its length and its own folders, videos and programs.

In the storage picker, the **+** next to a folder adds the whole folder; an
open folder can be added whole with the button at its top. A folder gives its
videos and its programs: a program airs as one, with its breaks, and the
videos it uses as blocks are left out, so they do not air twice. A video
picked by itself always airs.

Each takes an **order**: **By name** (folder after folder, as picked; each
folder's files by name, with Episode 2 before Episode 10), **Shuffled**, or
**Newest first** (every file, the ones changed last first).

**Keep episodes of the same programme apart** (on by default, with
**Shuffled**) keeps two episodes of one programme from airing one after the
other, not even with an ident between them: Basf 01, ident, Basf 02 does not
happen while another programme can air between them. A programme is the
folder with its programme sheet (`tvshow.nfo` and the like, as the
[guide](xmltv.md) finds it), so `Conexão Rural/2612` and `Conexão Rural/1912`
are the same programme when the sheet is in `Conexão Rural`; a folder without
one is a programme of its own. With a single programme, or one that has more
than half of the episodes, they still air, next to each other where nothing
else fits. Turn it off to shuffle freely.

**Only the newest** (the star on a picked folder) takes from that folder just
its newest video or program, the one sent or changed last, and leaves its
older episodes out. Mark the folder of a show that gets a new episode each
day: the day, in any order, airs that episode with the rest of what you
picked. "Newest" goes by the file's modification time: a file sent through
NoAr, or copied with plain `cp`, is as new as the copy, while `cp -p` and
`rsync -a` keep the date it had before.

**Idents before each programme** puts one ident before every programme of
the day or the block: a video, or an assembled program. With several idents,
or a folder of them, they take turns. Commercials, and idents among the
programmes, get none. Mark the idents as idents in Storage (or keep them in an
[idents folder](commercials.md)) so they air without the logo and the guide
counts them in the programme after them.

Generating changes nothing on air: the channel keeps its playlist and its
place in it until you save. The dialog keeps its setup in the browser, so the
next day opens with the same folders, blocks and idents: open the next day's
playlist, press **Generate**, check and save. **Start over** clears it.

The same can be done from a template, through the API or the command line. A
template could look like this:

```JSON
{
    "sources": [
        {
            "start": "00:00:00",
            "duration": "02:00:00",
            "shuffle": true,
            "paths": [
                "/path/to/folder/1"
            ]
        },
        {
            "start": "02:00:00",
            "duration": "04:00:00",
            "shuffle": false,
            "paths": [
                "/path/to/folder/2",
                "/path/to/folder/3",
                "/path/to/folder/4"
            ]
        },
        {
            "start": "06:00:00",
            "duration": "10:00:00",
            "shuffle": true,
            "paths": [
                "/path/to/folder/5"
            ]
        },
        {
            "start": "16:00:00",
            "duration": "06:00:00",
            "shuffle": false,
            "paths": [
                "/path/to/folder/6",
                "/path/to/folder/7"
            ]
        },
        {
            "start": "22:00:00",
            "duration": "02:00:00",
            "shuffle": true,
            "paths": [
                "/path/to/folder/8"
            ]
        }
    ]
}
```

Saved as a file in `./data`, it can be run in the container:

```BASH
docker exec noar noar -g 2026-09-04 - 2026-09-10 --template /data/playlist_template.json
```

Each block can also set:

- `"newest": true`: the newest files first (wins over `shuffle`);
- `"latest": ["Shows/Basf"]`: folders that give only their newest video or
  program; one not among `paths` is added after them;
- `"apart": true`: shuffled, episodes of the same programme do not follow each
  other;
- `"idents": ["Idents/Day", "Idents/open.mp4"]`: idents, folders or files,
  one before each programme of the block, in turn.

`paths` may name folders, video files or programs (`.program`). Through the
API, paths are inside the channel's storage.

Or through API:

```BASH
curl -X POST http://127.0.0.1:8787/api/playlist/1/generate/2026-09-05
    -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
    --data '{"template": {"sources": [\
                {"start": "00:00:00", "duration": "10:00:00", "shuffle": true, "paths": ["path/1", "path/2"]}, \
                {"start": "10:00:00", "duration": "14:00:00", "shuffle": false, "paths": ["path/3", "path/4"]}]}}'
```

Without a template, the body takes the day's `paths` (none for the whole
storage), `shuffle`, `newest`, `latest`, `apart` and `idents`:

```BASH
curl -X POST http://127.0.0.1:8787/api/playlist/1/generate/2026-09-05
    -H 'Content-Type: application/json' -H 'Authorization: Bearer <TOKEN>'
    --data '{"draft": true, "shuffle": true, "paths": ["Documentaries", "Shows/Basf"], "latest": ["Shows/Basf"], "apart": true, "idents": ["Idents"]}'
```

`"draft": true` only returns the playlist; without it, the day is saved
unless it already has a playlist.

## Trimmed videos

A video with a [saved trim](trim.md) goes into the generated day with its
trim as the in and out points, and only the trimmed part counts toward the
length of the day or block.
