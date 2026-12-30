# Code of others, changed

`bevy_mod_openxr` and `bevy_mod_xr` 0.6.0 from
[bevy_oxr](https://github.com/awtterpip/bevy_oxr) (MIT or Apache 2.0, the texts are
beside this file) connect Bevy with OpenXR. Only the feature `vr` uses them. They
are here because they had to be changed:

- `spaces.rs`: how fast a controller turns was thrown away; the linear speed was
  checked twice instead
- `jni` 0.21 instead of 0.20 and no fixed version of `android-activity`, so that there is
  one of each in the app
- `wgpu` without its default features, which would change the flat game's build, too
- Everything about Direct3D 12 is removed, and the drawn axes for testing hands
