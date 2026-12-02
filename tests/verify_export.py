"""Exercise the shipped Windows executable. Requires PyAV, Pillow and reference FFmpeg."""
import argparse
import array
import math
from pathlib import Path
import subprocess
import tempfile
import unittest
import wave

import av
from PIL import Image, ImageChops, ImageStat


def run(cmd):
    return subprocess.run(list(map(str, cmd)), capture_output=True, timeout=90)


def check(cmd):
    result = run(cmd)
    if result.returncode:
        raise AssertionError(result.stderr.decode("utf-8", "replace"))
    return result.stdout


def render(source, dest, *opts, start=.17, end=2.42):
    check([EXE, "--render", source, dest, "--start", start, "--end", end, *opts])
    return dest


def frames(path):
    with av.open(str(path)) as clip:
        return [f.to_image().convert("RGB") for f in clip.decode(video=0)]


class ExportTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.dir = Path(cls.temp.name)
        cls.source = cls.dir / "тест стерео.wav"
        with wave.open(str(cls.source), "wb") as w:
            w.setparams((2, 2, 48000, 0, "NONE", ""))
            samples = array.array("h")
            for n in range(48000 * 3):
                hz = 250 if n < 48000 else 1000
                amp = 24000 if n // 7500 % 2 else 6000
                samples.extend(int(amp * math.sin(n * hz * math.tau / 48000 + offset)) for offset in (0, .35))
            w.writeframes(samples.tobytes())
        cls.cover = cls.dir / "обложка.jpg"
        pic = Image.new("RGB", (405, 271), (61, 111, 143))
        exif = Image.Exif()
        exif[274] = 6
        exif[315] = "fixture-marker-original-artist"
        pic.save(cls.cover, exif=exif)

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def assert_mp4(self, path, size, duration, count):
        with av.open(str(path)) as clip:
            self.assertEqual(len(clip.streams), 2)
            v, a = clip.streams.video[0], clip.streams.audio[0]
            self.assertEqual((v.codec_context.name, v.codec_context.pix_fmt, a.codec_context.name, a.codec_context.sample_rate),
                             ("h264", "yuv420p", "aac", 48000))
            self.assertEqual((v.width, v.height), size)
            self.assertEqual(v.frames, count)
            for s in (v, a):
                self.assertAlmostEqual(float(s.duration * s.time_base), duration, delta=.001)
                self.assertLessEqual(s.metadata.keys(), {"language"})
            self.assertLessEqual(clip.metadata.keys(), {"major_brand", "minor_version", "compatible_brands"})
        data = path.read_bytes()
        self.assertLess(data.index(b"moov"), data.index(b"mdat"))
        for original in (b"fixture-marker", b"x264 - core", b"Lavc", b"Lavf"):
            self.assertNotIn(original, data)

    def test_black_square_and_very_short_exact_trim(self):
        for seconds, count in [(2.25, 3), (.051, 1)]:
            p = render(self.source, self.dir/"plain.mp4", "--title", "", "--style", "none", start=.48, end=.48+seconds)
            self.assert_mp4(p, (100, 100), seconds, count)
            self.assertLess(max(v[1] for v in frames(p)[0].getextrema()), 4)

    def test_source_tags_picture_orientation_and_text_placement(self):
        tagged = self.dir/"tagged.m4a"
        check([FFMPEG, "-v", "error", "-y", "-i", self.source, "-c:a", "aac", "-metadata", "artist=fixture-marker-audio", tagged])
        base = ["--cover", self.cover, "--style", "none", "--title", ""]
        plain = frames(render(tagged, self.dir/"notext.mp4", *base))[0]
        boxes = []
        for pos in ("top", "center", "bottom"):
            p = render(tagged, self.dir/f"{pos}.mp4", *base, "--artist", "Маяк", "--title", "День и ночь", "--text-position", pos)
            self.assert_mp4(p, (242, 360), 2.25, 3)
            raster = frames(p)[0]
            self.assertIsNotNone(ImageChops.difference(plain, raster).getbbox())
            mask = raster.convert("L").point(lambda x: 255 if x > 180 else 0)
            bounds = mask.getbbox()
            self.assertIsNotNone(bounds)
            boxes.append((bounds[1]+bounds[3])/2)
            self.assertNotIn("Маяк".encode(), p.read_bytes())
        self.assertLess(boxes[0]+45, boxes[1])
        self.assertLess(boxes[1]+45, boxes[2])

    def test_all_effects_animate_and_differ(self):
        arts = []
        styles = ("synthwave","kaleidoscope","vinyl","terrain","meteors","helix","eclipse","aurora",
                  "stars","circle","ring","orbit","rays","neon","spectrum","wave","scope")
        for name in styles:
            with self.subTest(style=name):
                p=render(self.source, self.dir/f"style-{name}.mp4", "--style", name, "--title", "", start=.3, end=1.44)
                self.assert_mp4(p,(360,360),1.14,18)
                stills=frames(p)
                self.assertGreater(len({im.resize((32,32)).tobytes() for im in stills}), 2)
                arts.append(stills[9].resize((40,40)).tobytes())
        self.assertEqual(len(set(arts)),len(styles))

    def test_lower_placement_color_intensity_and_portrait(self):
        common=["--cover",self.cover,"--title","","--style","ring"]
        full=frames(render(self.source,self.dir/"full.mp4",*common))[7]
        low=frames(render(self.source,self.dir/"low.mp4",*common,"--placement","bottom","--color","ff375c","--intensity","1.5"))[7]
        self.assertEqual(full.size,(242,360))
        self.assertGreater(sum(ImageStat.Stat(ImageChops.difference(full,low)).mean),12)
        top=low.crop((8,8,232,140))
        self.assertTrue(all(v < 4 for v in ImageStat.Stat(top).stddev))

    def test_trim_uses_selected_audio(self):
        for n,start,hz in ((0,.17,250),(1,1.42,1000)):
            p=render(self.source,self.dir/f"tone{n}.mp4","--title","","--style","none",start=start,end=start+.397)
            self.assert_mp4(p,(100,100),.397,1)
            raw = check([FFMPEG,"-v","error","-i",p,"-map","0:a:0","-ac","1","-ar","48000","-f","s16le","-"])
            s = array.array("h", raw)[2000:16000]
            rate = sum(a <= 0 < b for a,b in zip(s,s[1:]))*48000/len(s)
            self.assertAlmostEqual(rate,hz,delta=6)

    def test_audio_containers(self):
        for ext, codec in (("mp3","libmp3lame"),("aac","aac"),("flac","flac"),("ogg","libvorbis"),("opus","libopus"),("webm","libopus")):
            with self.subTest(container=ext):
                src=self.dir/f"in.{ext}"
                check([FFMPEG,"-v","error","-y","-i",self.source,"-c:a",codec,src])
                p=render(src,self.dir/f"out-{ext}.mp4","--style","none","--title","",start=.1,end=.35)
                self.assert_mp4(p,(100,100),.25,1)
        p=render(FIXTURE,self.dir/"frag.mp4","--style","none","--title","",start=.1,end=.35)
        self.assert_mp4(p,(100,100),.25,1)

    def test_manual_canvas_cadence_and_cover_fit(self):
        for aspect, edge, fps, size in [
            ("16:9", 1920, 60, (1920, 1080)),
            ("9:16", 1280, 24, (720, 1280)),
            ("1:1", 480, 25, (480, 480)),
            ("cover", 720, 30, (482, 720)),
        ]:
            with self.subTest(aspect=aspect):
                p = render(self.source, self.dir/"manual.mp4", "--aspect", aspect, "--edge", edge,
                           "--fps", fps, "--video-kbps", 1800, "--style", "none", "--title", "",
                           "--cover", self.cover, start=.17, end=.68)
                self.assert_mp4(p, size, .51, math.ceil(.51*fps))
                with av.open(str(p)) as clip:
                    packets = [packet for packet in clip.demux(video=0) if packet.pts is not None]
                    for prev, curr in zip(packets, packets[1:]):
                        self.assertAlmostEqual(float((curr.pts-prev.pts) * curr.time_base), 1/fps, places=5)
                pic = frames(p)[0]
                self.assertGreater(sum(pic.getpixel((size[0]//2,size[1]//2))), 190)
                if aspect == "16:9":
                    self.assertLess(max(pic.getpixel((12,size[1]//2))), 6)
                    lit = pic.convert("L").point(lambda x: 255 if x > 45 else 0).getbbox()
                    self.assertAlmostEqual((lit[2]-lit[0])/(lit[3]-lit[1]), 271/405, delta=.01)

    def test_manual_animation_one_fps_and_bitrate(self):
        opts = ["--aspect", "16:9", "--edge", 720, "--style", "terrain", "--title", ""]
        slow = render(self.source,self.dir/"slow.mp4",*opts,"--fps",1,start=.1,end=2.2)
        stills = frames(slow)
        self.assertEqual(len(stills),3)
        self.assertNotEqual(stills[0].tobytes(),stills[1].tobytes())
        rates = []
        for target in [100, 4500]:
            p = render(self.source,self.dir/f"rate{target}.mp4",*opts,"--fps",30,
                       "--video-kbps",target,start=.08,end=2.58)
            with av.open(str(p)) as clip:
                rates.append(clip.streams.video[0].bit_rate)
        self.assertGreater(rates[1], rates[0] * 2)

    def test_fonts_change_burned_in_cyrillic(self):
        rasters = []
        for font in ["Segoe UI", "Georgia", "Consolas", "Trebuchet MS", "Impact"]:
            with self.subTest(font=font):
                p = render(self.source,self.dir/"font.mp4","--font",font,"--style","none",
                           "--artist","Север","--title","Ветер над рекой",start=.1,end=.35)
                self.assert_mp4(p, (360,360), .25, 1)
                pic = frames(p)[0].convert("L").point(lambda v: 255 if v>160 else 0)
                self.assertIsNotNone(pic.getbbox())
                rasters.append(pic.tobytes())
        self.assertEqual(len(set(rasters)), 5)

    def test_invalid_video_settings_leave_file_alone(self):
        p = self.dir/"untouched.mp4"
        p.write_bytes(b"keep")
        for flag, value in [("--fps","17"),("--video-kbps","0"),("--aspect","3:0"),("--edge","30000")]:
            result=run([EXE,"--render",self.source,p,flag,value])
            self.assertNotEqual(result.returncode,0)
            self.assertEqual(p.read_bytes(),b"keep")

    def test_invalid_export_preserves_existing_file(self):
        path=self.dir/"existing.mp4";path.write_bytes(b"original")
        r=run([EXE,"--render",self.source,path,"--start","4","--end","6"])
        self.assertNotEqual(r.returncode,0)
        self.assertEqual(path.read_bytes(),b"original")


if __name__ == "__main__":
    args = argparse.ArgumentParser()
    args.add_argument("exe",type=Path)
    args.add_argument("reference_ffmpeg",type=Path)
    args.add_argument("fragmented_m4a",type=Path)
    opts=args.parse_args()
    EXE,FFMPEG,FIXTURE=(v.resolve() for v in (opts.exe,opts.reference_ffmpeg,opts.fragmented_m4a))
    unittest.main(argv=["verify_export"],verbosity=2)
