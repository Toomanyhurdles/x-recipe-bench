# Packaging

- `appimage/`: the AppImage every release ships (`build.sh`).
- `linux/`: the udev rule that lets ordinary users talk to Fujifilm cameras.
- `flatpak/`: a Flatpak manifest, desktop file and AppStream description,
  ready for a Flathub submission, and `local.yml` for building the source
  in this checkout. Generate `cargo-sources.json` first (see the
  manifest's top comment). Not yet built or tested.

## Building a Flatpak on Linux Mint or Ubuntu

```
sudo apt install flatpak-builder git python3-aiohttp python3-tomlkit
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 org.freedesktop.Sdk.Extension.rust-stable//25.08
git clone https://github.com/Toomanyhurdles/x-recipe-bench.git
cd x-recipe-bench/packaging/flatpak
wget https://raw.githubusercontent.com/flatpak/flatpak-builder-tools/master/cargo/flatpak-cargo-generator.py
python3 flatpak-cargo-generator.py ../../Cargo.lock -o cargo-sources.json
flatpak-builder --user --install --force-clean build local.yml
flatpak run io.github.Toomanyhurdles.XRecipeBench
```

To make one file to share: `flatpak build-bundle ~/.local/share/flatpak/repo X-Recipe-Bench.flatpak io.github.Toomanyhurdles.XRecipeBench`
(installed with `flatpak install --user X-Recipe-Bench.flatpak`).

Inside a Flatpak, the Recipes folder is `Documents/X Recipe Bench/Recipes`
and the settings are in `~/.var/app/io.github.Toomanyhurdles.XRecipeBench/`.
The camera is found through udev (`/run/udev`), and the desktop's camera
service is stopped through `flatpak-spawn --host`, as the AppImage does.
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

Both build from the `v0.24.0` tag, so publish that release on GitHub first.
