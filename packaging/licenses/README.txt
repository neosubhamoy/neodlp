NeoDLP shows video previews with mpv and FFmpeg. On Windows and macOS their
libraries are shipped with the app, unchanged, as builds without GPL parts:

  mpv      GNU Lesser General Public License, version 2.1 or later
           https://github.com/mpv-player/mpv
  FFmpeg   GNU Lesser General Public License, version 3 or later
           https://github.com/FFmpeg/FFmpeg

On Windows mpv also needs the Vulkan loader, "vulkan-1.dll" (Apache License 2.0,
see VulkanRT.txt), from https://github.com/KhronosGroup/Vulkan-Loader

Sources and build scripts of mpv and FFmpeg:

  Windows  https://github.com/zhongfly/mpv-winbuild
  macOS    https://github.com/media-kit/libmpv-darwin-build

NeoDLP loads them while it runs, so you can replace them with your own builds:
"libmpv-2.dll" beside the app on Windows, the files in "Contents/Frameworks"
on macOS. Without them only the preview is missing.

The licences are in this folder. Version 3 of the LGPL adds to the GPL, which
is here for that reason.
