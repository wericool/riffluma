# Reference audio

`tone.m4a` is a generated 440 Hz sine wave, stereo AAC at 48 kHz, in a fragmented MP4 container. Several tests depend on fragment boundaries and on a duration longer than two seconds.

~~~sh
ffmpeg -f lavfi -i "sine=frequency=440:sample_rate=48000:duration=2.5" -ac 2 -c:a aac -b:a 96k -map_metadata -1 -fflags +bitexact -flags:a +bitexact -metadata encoder= -movflags +frag_keyframe+empty_moov+default_base_moof -frag_duration 500000 tone.m4a
~~~
