#!/usr/bin/env bash
# Build the embedded Windows media worker from the source archives accompanying v2.2.1.
set -euo pipefail
export PATH="/ucrt64/bin:/usr/bin:$PATH"
project="$(cd "$(dirname "$0")" && pwd -P)"
cache="$project/.media-build"
mkdir -p "$cache/sources"
sources="$cache/sources"
rev=31e19f92f00c7003fa115047ce50978bc98c3a0d
ff=ffmpeg-8.1.4.tar.xz
x264="x264-$rev.tar.gz"
fetch() {
    local file="$1" url="$2" digest="$3"
    if [[ ! -f "$sources/$file" ]]; then
        curl --fail --location --retry 3 "$url" -o "$sources/$file.part"
        mv -- "$sources/$file.part" "$sources/$file"
    fi
    (cd "$sources" && printf '%s  %s\n' "$digest" "$file" | sha256sum --check)
}
fetch "$ff" "https://ffmpeg.org/releases/$ff" 8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
fetch "$x264" "https://github.com/wericool/riffluma/releases/download/v2.2.1/$x264" eb4dd833a9fd10e725bc1f462870a7b8a26410ea6493dba4c53267fd8ccede3c
work="$(mktemp -d "$cache/work.XXXXXXXX")"
clean_work() {
    local checked
    checked="$(cd "$work" && pwd -P)" || return
    if [[ "$checked" == "$cache"/work.* ]]; then rm -rf -- "$checked"; fi
}
trap clean_work EXIT
mkdir "$work/x264" "$work/ffmpeg"
tar -xf "$sources/$x264" --strip-components=1 -C "$work/x264"
tar -xf "$sources/$ff" --strip-components=1 -C "$work/ffmpeg"
cd "$work/x264"
./configure --prefix="$work/prefix" --enable-static --disable-cli --disable-opencl --bit-depth=8 --chroma-format=420
make -j12
make install

# Build in the unpacked sources so that __FILE__ and the recorded configuration are portable.
export PKG_CONFIG_PATH="$work/prefix/lib/pkgconfig"
cd "$work/ffmpeg"
./configure --prefix=/usr/local --enable-gpl --enable-libx264 \
  --disable-everything --disable-autodetect --disable-network --disable-doc --disable-debug \
  --disable-ffplay --disable-ffprobe --disable-avdevice --disable-shared \
  --enable-static --enable-small --enable-ffmpeg --enable-swscale --enable-swresample \
  --extra-ldflags="-static" --pkg-config-flags="--static" \
  --enable-protocol=file,pipe \
  --enable-demuxer=mov,mp3,aac,ogg,matroska,wav,flac,aiff,asf,ac3,eac3,caf,pcm_s16le,rawvideo \
  --enable-decoder=aac,aac_latm,mp3float,mp3,mp2,opus,vorbis,flac,alac,wmav1,wmav2,ac3,eac3,adpcm_ima_wav,adpcm_ms,pcm_s8,pcm_u8,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_s32be,pcm_f32le,pcm_f32be,pcm_f64le,pcm_f64be,rawvideo \
  --enable-encoder=aac,libx264,pcm_s16le \
  --enable-parser=aac,aac_latm,mpegaudio,opus,vorbis,flac,ac3,h264 \
  --enable-muxer=mp4,pcm_s16le --enable-bsf=filter_units,setts,h264_metadata \
  --enable-filter=aresample,aformat,anull,atrim,asetpts,format,scale,null,trim,setpts,buffer,buffersink,abuffer,abuffersink
make -j12 ffmpeg.exe
strip -o "$work/media.exe" ffmpeg.exe
"$work/media.exe" -version | sed -n '1p'
gzip -9n -c "$work/media.exe" > "$work/media.exe.gz"
mv -- "$work/media.exe.gz" "$project/resources/media.exe.gz"
