# Catnip
A caffeine alternative for wayland, controllable over dbus

Supports a timer mode that will leave your system awake for a given amount of time before returning to the normal sleep duration

## Installation
Download and run `cargo install --path .`, then add `exec catnip` to your sway config, or similar for your system.

## Controls
```
$ busctl --user call org.gratejames.catnip /org/gratejames/catnip org.gratejames.catnip StartTimer u 30
$ busctl --user call org.gratejames.catnip /org/gratejames/catnip org.gratejames.catnip Enable
$ busctl --user call org.gratejames.catnip /org/gratejames/catnip org.gratejames.catnip Disable
```

# TODO
Add commands to interface with the background program without using dbus (Or rather, that issue the dbus commands on your behalf)
In case you're not plugging this into something else, or if that would be an easier way for you to connect it.
