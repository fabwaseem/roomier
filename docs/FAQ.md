# Questions and answers

**Is it safe?**
It is careful: see [how removal is kept safe](../README.md#how-removal-is-kept-safe). It is also a first release, and nobody outside the project has audited it. Keep a backup, as you should with any program that can remove files.

**Why does my system warn me about it?**
The files are not signed. [INSTALL.md](INSTALL.md) shows how to check them.

**I removed 20 GB and the drive is just as full. Why?**
The items are in the Recycle Bin. The space comes free when you empty it.

**Why do the numbers differ from what my system says?**
Some space belongs to folders your account may not open, to restore points, to file system records or to the bin. Files with several names are counted once.

**Why can I not remove a certain folder?**
The reason is written beside the button. It is usually a system or program folder, or it contains one. For programs, use the uninstaller.

**Something was "left in place". Why?**
It changed between the survey and the removal. Survey again and look at it once more.

**Does it clean the registry or make my computer faster?**
No.

**Will it remove caches by itself?**
No. It removes nothing without your review.

**Does it work with OneDrive, iCloud and similar?**
Files that are online only are shown and never downloaded or removed. Removing a synced file that is on your computer also removes it from the service, and the review says so. This was tested with files made for the purpose, not with real accounts.

**Does it work on network drives?**
It can survey them. They usually have no bin, so items can only be deleted for good, if you switched that on.

**Does it run on Linux or macOS?**
Not yet. Contributions are welcome.

**What does it cost?**
Nothing. It is free software under the [AGPL](../LICENSE).
