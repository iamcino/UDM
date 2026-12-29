# Downloads

**English** · [Tiếng Việt](DOWNLOADS.vi.md) · [Index](README.md)

## Download one file

Paste the link into the box at the top of the main window and press **Enter**.

To choose the name, folder, category or number of connections, leave the box empty and press **Add**. UDM asks the server for the name and size first and downloads nothing until you press the download button.

## Download many files

| You have | Do this |
|---|---|
| A few links | Press **Add** and paste one link per line. |
| Numbered files, such as `photo-01.jpg` to `photo-50.jpg` | Press **Batch**, write `photo-*.jpg` and enter the range. |
| A text file with links | Open **More actions** by the list and choose **Import**. |
| Links you often copy | Turn on **Watch the clipboard** in **Settings > Clipboard**, or drop links on the **Drop target**. |

## Pause and continue

What has arrived is kept in `<name>.udm.part` in the download folder. UDM continues only when the server confirms it is still the same file. If the server can't, UDM starts again from the beginning.

When the network fails, UDM waits for it and goes on by itself, for up to 12 hours. A link that never answered is given up after a few minutes. When the disk is full, free some space and the download goes on by itself.

If UDM closed or the PC restarted while files were downloading, UDM asks at the next start whether to continue. To continue without being asked, turn on **Continue downloads when UDM opens** in **Settings > Downloads**.

## When a link expires

Many sites make links that work only for a while. When that happens:

1. Open the page you downloaded from and copy the new link.
2. Right-click the failed or paused download and choose **Replace link**.
3. Paste the new link and press **Continue download**.

UDM checks that it is the same file. If it isn't, what you already have is kept.

## Check the finished file

If the site gives a checksum, open **Advanced** when you add the download and paste it, for example `sha256:9f86d0…`. UDM accepts SHA-256, SHA-512, SHA-1, MD5 and BLAKE3. When it doesn't match, the download fails instead of finishing.

## Remove

- **Move to Recycle Bin**: removes the file and its row.
- **Remove from List**: keeps a finished file. An unfinished part is deleted.
- **Clear finished**: removes the finished rows and keeps the files.
