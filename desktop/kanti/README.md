# Kanti Tiny 1.0.1

The engine, embedded voice weights, dictionary and license files are
verbatim from [kantiai/kanti-tts at 885c4bd](https://github.com/kantiai/kanti-tts/tree/885c4bd9a292bd1538ec7192a98d0431f23ce520).
The build checks the matching entries from upstream's SHA256SUMS. It uses
the C99 CPU build flags from the upstream Makefile. No network access,
separate service or model installation is required.

To update, copy the same files and corresponding SHA256SUMS entries from
one reviewed upstream commit and update the pin above. Check the licenses
and the upstream sample tests before running the desktop tests. The app
ships LICENSE, NOTICE and CMUDICT-LICENSE in Contents/Resources/Kanti.

Keep Flow's streaming, trimming and playback code outside this snapshot.
The engine shares mutable buffers, so serialize calls across all speakers.
