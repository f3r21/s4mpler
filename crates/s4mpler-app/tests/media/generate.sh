#!/bin/sh
# Writes the test audio of this folder from generated signals (CONTRIBUTING.md, Tests):
# a 441 Hz sine in every format M1-AC-01 lists, and one second of noise as a 320 kbit/s
# MP3 that the M1-AC-03 benchmark repeats to 15 minutes. Needs ffmpeg with libmp3lame.
# The files are committed; run this only to change them.
set -eu
cd "$(dirname "$0")"

ff() {
    ffmpeg -hide_banner -loglevel error -y "$@"
}
tone() {
    # $1 rate, $2 channels: 0.5 s of a 441 Hz sine at -6 dBFS.
    echo "sine=frequency=441:sample_rate=$1:duration=0.5,volume=0.5,aformat=channel_layouts=$(layout "$2")"
}
layout() {
    if [ "$1" = 1 ]; then echo mono; else echo stereo; fi
}
plain="-map_metadata -1 -fflags +bitexact -flags:a +bitexact"

# Lossless: 0.5 s exactly.
ff -f lavfi -i "$(tone 44100 1)" $plain -c:a pcm_s16be tone.aiff
ff -f lavfi -i "$(tone 48000 2)" $plain -c:a flac tone.flac
ff -f lavfi -i "$(tone 44100 2)" $plain -c:a alac tone-alac.m4a
# Lossy: about 0.5 s; the encoders add their delay and padding.
ff -f lavfi -i "$(tone 44100 2)" $plain -c:a libmp3lame -b:a 128k tone.mp3
ff -f lavfi -i "$(tone 48000 1)" $plain -c:a aac -b:a 96k tone-aac.m4a
ff -f lavfi -i "$(tone 44100 2)" $plain -c:a aac -b:a 128k -f adts tone.aac

# 1 s of stereo noise at 44.1 kHz, CBR 320 kbit/s, without the bit reservoir, a Xing
# header or ID3 tags, so copies of the file joined end to end are one valid MP3 stream.
ff -f lavfi -i "anoisesrc=sample_rate=44100:duration=1:amplitude=0.5,aformat=channel_layouts=stereo" \
    $plain -c:a libmp3lame -b:a 320k -reservoir 0 -write_xing 0 -id3v2_version 0 noise-320k.mp3
