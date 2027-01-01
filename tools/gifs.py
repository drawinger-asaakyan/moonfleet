"""Гифки README из кадров examples/reel.rs: python tools/gifs.py ПАПКА. Нужны Pillow и imageio_ffmpeg.
Сначала кадры в картинки: python tools/cells.py ПАПКА/*.cells"""
import pathlib, shutil, subprocess, sys, tempfile
import imageio_ffmpeg
src = pathlib.Path(sys.argv[1])
out = pathlib.Path(__file__).resolve().parent.parent / 'docs' / 'media'
CUTS = {'battle': [(146, 262)], 'laser': [(6, 52)], 'warp': [(4, 42), (102, 132)]}
for name, cuts in CUTS.items():
    with tempfile.TemporaryDirectory() as t:
        frames = [n for a, b in cuts for n in range(a, b)]
        for i, n in enumerate(frames):
            shutil.copy(src / f'{name}{n:03}_scr.png', f'{t}/{i:04}.png')
        # Кадр ровно вдвое меньше; без сглаживания палитры пиксели остаются чистыми.
        subprocess.run([imageio_ffmpeg.get_ffmpeg_exe(), '-y', '-loglevel', 'error', '-framerate', '15', '-i', f'{t}/%04d.png',
                        '-vf', 'scale=750:-1:flags=area,split[a][b];[a]palettegen=max_colors=96:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle',
                        str(out / f'{name}.gif')], check=True)
    print(name, len(frames), 'кадров', round((out / f'{name}.gif').stat().st_size / 1e6, 1), 'МБ')
