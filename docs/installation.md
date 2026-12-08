# Installation

**There is nothing to install yet.** No image has been built and no installer
exists. This page states the plan and the honest current state, so nobody
downloads a file that does not work.

## Current state

- No downloadable image.
- No ISO.
- The desktop shell can be drawn as a preview with `cargo run -p shell`
  (see `docs/development.md`).
- The image definition is `os/image/Containerfile`. It is written but untested.

## Planned installation path

The operating system is an image, not a package list. Installation writes a
release image to a disk and boots it.

### From the image itself (development)

Run on a Fedora host with `podman`, with the target disk unmounted:

```sh
podman run --rm --privileged --pid=host -v /dev:/dev \
  -v /var/lib/containers/storage:/var/lib/containers/storage \
  quay.io/fedora/fedora-bootc:45 \
  bootc install to-disk --target-imgref cmplx-os:dev /dev/nvme0n1
```

`bootc install to-disk` sets up a simple layout, an EFI system partition and the
image's default filesystem. It is documented upstream as the simple path; the
graphical installer will use `bootc install to-filesystem` with a chosen layout.

Storage layout (Btrfs or XFS) is not decided yet. Fedora bootc has no default
filesystem, so this choice is ours and must be made before the first image.

### Planned graphical installer

1. Pick a language and a keyboard layout.
2. Pick a disk. Show what will be erased.
3. Choose a storage layout, with encryption offered.
4. Create the first user. No default password, no shared account.
5. Install the image, then reboot into the deployment.
6. First boot opens Welcome.

Encryption, dual boot and recovery are part of the installer design. They are
not implemented.

## First boot

- A user session starts the shell.
- Welcome appears once and can be reopened from Software.
- Applications are installed with Software, from Flathub and the ArtCraft
  remote. The base image does not change.

## Updates and rollback

Planned: `bootc upgrade` downloads a new deployment. The previous deployment
stays bootable. `bootc rollback` switches back. The Updates application drives
this through a Polkit-authorised service. Not implemented yet.
