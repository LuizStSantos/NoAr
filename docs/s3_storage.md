# S3 storage

A channel can keep its storage folder the same as a folder of an S3 bucket,
both ways. It works with any service that speaks the S3 API: AWS S3, MinIO,
Cloudflare R2, Wasabi, Backblaze B2 and others.

- What editors put in the bucket appears in **Storage**, ready to schedule.
- What is uploaded, renamed or deleted in **Storage** reaches the bucket.

The playout never reads the bucket. It plays the local copy, so a slow or
unreachable bucket cannot take the channel off air. The storage folder
therefore needs room for the whole library.

## Setting it up

Open **Settings › S3 storage** (global and channel admins):

| Field | What to enter |
|---|---|
| **Keep the storage in S3** | Turns the sync on. |
| **Service address** | Empty for AWS S3. Otherwise the service's address, such as `https://<account>.r2.cloudflarestorage.com` or `http://minio:9000`. |
| **Region** | `us-east-1` when unsure; `auto` for Cloudflare R2. |
| **Bucket name** | The bucket. |
| **Folder in the bucket** | One folder per channel, such as `channel-1`; empty for the whole bucket. |
| **Access key / Secret key** | Keys that can list, read, write and delete in that folder. |
| **Bucket in the address path** | On for MinIO and most services (`https://host/bucket`). Off for `https://bucket.host`. AWS S3 without an address ignores it. |
| **Minutes between runs** | 1 to 1440; 5 by default. |

**Test the connection** lists the bucket folder with what is typed, before
saving. **Save** starts the first run at once.

The secret key is never shown again. Leave the field empty to keep the
saved one. NoAr uses only the keys given here, never the server's
environment or a cloud metadata service. The key is stored in NoAr's
database, so protect that file, and give NoAr keys limited to the folder it
syncs.

Two channels cannot keep the same storage folder in S3.

## How a run works

Each run lists both sides and compares every file with what the last run
saw of it:

- **New on one side.** The file is copied to the other.
- **Changed on one side.** The changed copy replaces the other.
- **Deleted on one side.** It is deleted on the other side too, unless it was
  changed there meanwhile; then the change wins and is copied back.
- **Changed on both sides.** The newer copy wins. The page counts these
  conflicts.

When a folder and a bucket that already hold the library are connected for
the first time, files with the same name and size count as the same file, so
nothing is copied.

Runs happen every few minutes and after each change in **Storage**. **Sync
now** runs one at once.

## Safety

- **Files in use are left alone.** A file changed in the last 15 s may still
  be being written, so the next run takes it. Hidden files and folders (whose
  names start with a dot) stay out, as do uploads still in progress
  (`*.uploading`) and conversions in progress.
- **No half files.** A file comes down under a hidden name and takes its place
  only once complete, so the playout, the Storage page and the folder watcher
  never see half a file. A file going up that changes meanwhile is sent again
  on the next run.
- **The clip on air stays.** The clip on air and the next two are never
  deleted locally, even if they were deleted in the bucket. They go on a
  later run.
- **Mass deletions wait for you.** A run that would delete more than half of
  the known files (and more than two) holds those deletions back. This
  catches a bucket that was emptied or swapped by mistake. The page shows a
  warning; **Apply the deletions** carries them out on the next run.
- **A missing storage folder stops the run.** An unmounted disk could
  otherwise look like a library that was deleted.
- **Settings changes start over.** Another bucket, folder or storage path
  starts the sync from scratch, so nothing is taken for deleted.
- **Safe object names.** Object names that would point outside the storage
  folder (`..`, empty parts) are refused. Files whose names cannot be object
  names are listed as failures.

Large files go up in 16 MiB parts. Copies are retried on network errors; a
stalled connection fails after 60 s and the next run tries again.

## What the page shows

The **Sync** card shows:

- the state, and the file being copied;
- the last and next run;
- the last result: files up, down, deleted on each side and kept the same,
  with the bytes moved;
- the last error, if a run could not be done (for example the bucket cannot
  be listed);
- the files that failed, which the next run tries again.

## Limits

- An empty folder is not copied up: S3 has folders only as part of object
  names. An empty folder made in an S3 console (an empty object ending in
  `/`) is created locally.
- Files are compared by size, change time and the bucket's tag, not by
  content. Two different files of the same name and size, met for the first
  time, count as the same file.
- Symbolic links in the storage folder are not followed.
- Uploads that arrive through the bucket are not converted to the output
  format ([Converting uploaded videos](uploads.md) applies only to the
  Storage page).

See the [API](api.md#s3-storage) to set it up and run it from scripts.
