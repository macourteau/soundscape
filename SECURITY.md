# Security

## Reporting a vulnerability

Report it privately [on GitHub](https://github.com/macourteau/soundscape/security/advisories/new), not in a public issue or pull request. Say which version of the program you used, or that it was the page, and how to make it happen. If a file triggers it, attach the file.

One person maintains Soundscape, so an answer can take a few days.

## Versions that get fixes

The published page and the latest release of the command-line program. A fix goes into the next release, and earlier releases are not updated.

## Scope

The page is static. It has no server and no accounts, and it makes no requests to other sites. In scope there:

- running code in the page through a link or anything else that comes from outside
- a request to another site

The command-line program reads replay files and files with changes, which may come from someone else. In scope there:

- reading or writing files that the command did not name
- running code from such a file
- a crash that corrupts memory

A file that asks for hours of music takes long to render and fills the disk. That is what it is for, and no vulnerability.

The release workflow and the signatures of the released files are in scope too.
