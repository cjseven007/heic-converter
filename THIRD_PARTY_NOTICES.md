# Third-party notices

HEIC Converter is MIT licensed (see `LICENSE`). It is built on, and ships with, the
open-source software below. Their licenses apply to those parts.

## FFmpeg (bundled program)

The installers include unmodified `ffmpeg` and `ffprobe` executables, which the app runs
as separate programs to read, convert and play videos.

- License: **GNU Lesser General Public License (LGPL) v2.1 or later**. The bundled
  builds are the "lgpl" variant, which leaves out GPL-only parts such as x264 and x265.
  The full license text is installed next to the app as `licenses/FFMPEG-LICENSE.txt`.
- Builds: https://github.com/BtbN/FFmpeg-Builds (`ffmpeg-master-latest-<platform>-lgpl`).
  The exact FFmpeg version is printed by `ffmpeg -version`.
- Source code: https://ffmpeg.org/download.html and https://github.com/FFmpeg/FFmpeg.
  The build scripts are at https://github.com/BtbN/FFmpeg-Builds.
- You can replace the bundled FFmpeg with your own build: put `ffmpeg` and `ffprobe` in
  the app's folder, or set the `HEIC_FFMPEG_DIR` environment variable to their folder.
- FFmpeg is a trademark of Fabrice Bellard, originator of the FFmpeg project.
- These builds include other libraries under their own permissive licenses, among them
  OpenH264 (BSD-2-Clause; "OpenH264 Video Codec provided by Cisco Systems, Inc."),
  Kvazaar (BSD-3-Clause), zimg (WTFPL) and libwebp (BSD-3-Clause).

## Rust libraries (compiled into the app)

| Library | License | Used for |
|---|---|---|
| [tauri](https://github.com/tauri-apps/tauri) and its plugins (dialog, opener, log, updater, process) | Apache-2.0 OR MIT | App shell |
| [zune-heic](https://github.com/etemesi254/zune-image) | MIT OR Apache-2.0 OR Zlib | HEIC/HEIF decoding |
| [image](https://github.com/image-rs/image) | MIT OR Apache-2.0 | JPEG/PNG/WebP/GIF/BMP/TIFF reading, PNG writing, resizing |
| [jpeg-encoder](https://github.com/vstroebel/jpeg-encoder) | (MIT OR Apache-2.0) AND IJG | JPEG writing |
| [webp](https://github.com/jaredforth/webp) + libwebp | MIT OR Apache-2.0; libwebp BSD-3-Clause | WebP writing |
| [qcms](https://github.com/FirefoxGraphics/qcms) | MIT | Display P3 to sRGB colour conversion |
| [kamadak-exif](https://github.com/kamadak/exif-rs) | BSD-2-Clause | Reading and writing EXIF |
| [trash](https://github.com/Byron/trash-rs) | MIT | Moving files to the Recycle Bin / Trash |
| [rayon](https://github.com/rayon-rs/rayon), [serde](https://github.com/serde-rs/serde), [serde_json](https://github.com/serde-rs/json), [log](https://github.com/rust-lang/log), [percent-encoding](https://github.com/servo/rust-url) | MIT OR Apache-2.0 | Parallelism, data, logging |

**IJG notice** (required by jpeg-encoder): this software is based in part on the work of
the Independent JPEG Group.

These libraries pull in further dependencies, nearly all MIT and/or Apache-2.0. To
produce a complete list with license texts, run
`cargo install cargo-about && cargo about generate about.hbs` in `src-tauri`.

## JavaScript libraries (bundled into the app's UI)

| Library | License |
|---|---|
| React, React DOM | MIT |
| Radix UI, shadcn/ui components | MIT |
| Tailwind CSS | MIT |
| lucide-react (icons) | ISC |
| sonner (notifications) | MIT |
| class-variance-authority | Apache-2.0 |
| clsx, tailwind-merge | MIT |
| @tauri-apps/api and plugins | Apache-2.0 OR MIT |

## Patents

HEIC images and most iPhone videos use the HEVC (H.265) codec, and H.264 is used for
"Compatible" video conversion. These codecs are covered by patents in some countries.
The open-source licenses above cover the code, not those patents. Check what applies
where you live, especially before distributing the app commercially.
