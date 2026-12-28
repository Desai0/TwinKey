# TwinKey

The bundled English and Russian frequency indexes are filtered, rescaled by
usage in the app and compiled from Hermit Dave's FrequencyWords (2018,
OpenSubtitles via OPUS). The derived frequency data remain available under
CC BY-SA 4.0. See tools/dictionaries.py and the build script for the transformation.

- https://github.com/hermitdave/FrequencyWords
- https://opus.nlpl.eu/OpenSubtitles.php
- https://creativecommons.org/licenses/by-sa/4.0/

The spelling feed from https://github.com/crate-ci/typos and the safe ё list
from https://github.com/e2yo/eyo-kernel are used under the accompanying MIT
licenses. The English feed is filtered for unambiguous replacements and
the Russian data are expanded into inflected forms.

Onest by The Onest Project Authors, from https://github.com/google/fonts/tree/main/ofl/onest.
Static instances at weights 430, 610 and 720. See OFL-Onest.txt.

The local context model uses aggregate word and sequence frequencies from the
English and Russian sentence exports of Tatoeba, released under CC BY 2.0 FR.
See TATOEBA.txt for attribution and the source archive identifiers, and
tools/context.py for normalization, partitioning and counting.
