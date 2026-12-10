These tiny, self-generated fixtures contain one second of 44.1 kHz stereo audio.
Each frame is a 440 Hz sine, with the right channel negated. The amplitude is
20000/32768 × 0.8 between 0.2 and 0.8 seconds, otherwise 20000/32768 × 0.1.
Samples are rounded to signed 16-bit integers before encoding. No music or
third-party recording is included.

Encoders used: LAME 3.100 (96 kbps MP3, --resample 44.1); macOS afconvert (AAC-LC and ALAC M4A,
16-bit big-endian AIFF); FLAC CLI; libsndfile/libvorbis (Ogg/Vorbis). Apple
encoders may include container padding. Tests use the actual decoded PCM
frames consistently rather than presuming every container has identical tails.
Fixtures are checked in; running app/tests does not require these encoders.
