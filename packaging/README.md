# Packaging

- `appimage/`: the AppImage every release ships (`build.sh`).
- `linux/`: the udev rule that lets ordinary users talk to Fujifilm cameras.
- `flatpak/`: a Flatpak manifest, desktop file and AppStream description,
  ready for a Flathub submission. Generate `cargo-sources.json` first (see
  the manifest's top comment). Not yet built or tested.
- `aur/`: a PKGBUILD for the Arch User Repository, building from the
  release tag. Not yet tested on Arch.

## Getting listed

**Flathub** (shows the app in GNOME Software, KDE Discover and other
software centres): fork github.com/flathub/flathub, add the three files
from `flatpak/` plus `cargo-sources.json` on a new branch, and open a pull
request against `new-pr`, following
https://docs.flathub.org/docs/for-app-authors/submission. Reviewers check
the permissions; USB access (`--device=all`) is normal for camera apps.

**AUR**: make an account at aur.archlinux.org with an SSH key, clone
`ssh://aur@aur.archlinux.org/x-recipe-bench.git`, copy in the PKGBUILD,
run `makepkg --printsrcinfo > .SRCINFO`, test with `makepkg -si`, then
commit and push.

Both build from the `v0.23.0` tag, so publish that release on GitHub first.
