import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(import.meta.dirname);
const OUT_MP4 = path.join(ROOT, 'out');
const OUT_MEDIA = path.resolve(ROOT, '..', 'docs', 'media');

fs.mkdirSync(OUT_MP4, { recursive: true });
fs.mkdirSync(OUT_MEDIA, { recursive: true });

const browserExec = process.env.REMOTION_BROWSER_EXECUTABLE;
const browserArgs =
  browserExec && fs.existsSync(browserExec) && fs.statSync(browserExec).isFile()
    ? ['--browser-executable', browserExec]
    : [];

const jobs = [
  { id: 'HeroSwitch', file: 'hero-switch', fps: 24, width: 900 },
  { id: 'AutoWifi', file: 'auto-wifi', fps: 24, width: 900 },
  { id: 'Architecture', file: 'architecture', fps: 24, width: 900 },
];

for (const job of jobs) {
  const mp4 = path.join(OUT_MP4, `${job.file}.mp4`);
  const gif = path.join(OUT_MEDIA, `${job.file}.gif`);
  const palette = path.join(OUT_MP4, `${job.file}-palette.png`);

  console.log(`\n==> Rendering Remotion composition ${job.id}...`);
  execFileSync(
    'npx',
    [
      'remotion',
      'render',
      'src/index.ts',
      job.id,
      mp4,
      '--codec=h264',
      '--crf=16',
      '--overwrite',
      ...browserArgs,
    ],
    { cwd: ROOT, stdio: 'inherit' },
  );

  console.log(`==> Converting ${job.file}.mp4 -> palette-optimized GIF...`);
  const vf = `fps=${job.fps},scale=${job.width}:-1:flags=lanczos`;
  execFileSync(
    'ffmpeg',
    [
      '-y',
      '-i',
      mp4,
      '-vf',
      `${vf},palettegen=stats_mode=diff:max_colors=192`,
      '-frames:v',
      '1',
      '-update',
      '1',
      palette,
    ],
    { stdio: 'inherit' },
  );
  execFileSync(
    'ffmpeg',
    [
      '-y',
      '-i',
      mp4,
      '-i',
      palette,
      '-lavfi',
      `${vf}[x];[x][1:v]paletteuse=dither=bayer:bayer_scale=3:diff_mode=rectangle`,
      '-loop',
      '0',
      gif,
    ],
    { stdio: 'inherit' },
  );

  const sz = (fs.statSync(gif).size / 1024).toFixed(0);
  console.log(`  ✓ ${gif} (${sz} KB)`);
}
