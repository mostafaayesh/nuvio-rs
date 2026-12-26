# Native Matroska Dolby Vision on webOS 9.2.4 (LG B4 / k24)

Status: working on the rooted OLED65B4PUA (webOS 9.2.4-44, GStreamer 1.18.5). Verified with a
Comet Dolby Vision Profile 8.1 MKV through the S2 URI probe: `videoInfo hdrType=DolbyVision`
without any `DolbyHdrInfo` Load declaration, and the picture is no longer dim.

## Why MKV DV was HDR10 before

webOS 9.2.4's `matroskademux` (`/usr/lib/gstreamer-1.0/libgstmatroska.so`, GStreamer 1.18.5,
LG build) skips Matroska `BlockAdditionMapping` elements and never emits `dolby-vision` caps.
The native URI route (`com.webos.media`) therefore decodes the HDR10 base layer and reports
`hdrType=HDR10`. Adding `option.externalStreamingInfo.contents.DolbyHdrInfo` on the Load only
forces the TV into Dolby Vision picture mode over that base-layer decode (dim fake DV), so the
app no longer sends it.

LG's webOS 25 GStreamer source (`github.com/lgstreamer/gstreamer-webos-25`, branch
`@1240.webos4tv`, `subprojects/gst-plugins-good/gst/matroska/matroska-demux.c`) contains the
missing BlockAdditionMapping parser and `dolby-vision` / `dolby-vision-profile` caps code.
`docs/firmware/matroska-dv.patch` ports those hunks into upstream gst-plugins-good 1.18.5.

## TV-side installation (root)

The patched plugin is deployed at `/var/lib/webosbrew/gst-dv/libgstmatroska.so` and bind-mounted
over the stock plugin at boot by `/var/lib/webosbrew/init.d/60-gst-dv-test`:

```sh
#!/bin/sh
mount --bind /var/lib/webosbrew/gst-dv/libgstmatroska.so /usr/lib/gstreamer-1.0/libgstmatroska.so 2>/dev/null
```

To revert: delete `/var/lib/webosbrew/init.d/60-gst-dv-test` (and optionally the plugin) and
reboot.

## Port notes

- Compiled for the TV's 32-bit ARM EABI5 userland against the GStreamer 1.18.5 headers and
  the webOS NDK sysroot; the bare-metal `arm-none-eabi-gcc` needs `-fno-short-enums`, otherwise
  GStreamer struct layouts break.
- The port resets the DV parser state per `TrackEntry`, guards the `BlockAddIDExtraData` read by
  size, and applies DV caps only to video tracks.
- `demux->dolby_vision_support` is forced to `TRUE` for the test (the real LG smart-property
  callback exists on 9.2.4 but its handler is closed).
- Profile 7 is still left on the HDR10 path; profiles 4/5/8/9/10 emit the DV caps.
- App side: the temporary `DolbyHdrInfo` URI Load declaration (commit `4e1dae4`) was reverted
  in `8d1b01c`; the app again plays HDR10 on stock firmware and gets real DV when the patched
  demuxer is present.
