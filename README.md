# Catnip
A caffeine alternative for wayland, controllable over dbus

Supports a timer mode that will leave your system awake for a given amount of time before returning to the normal sleep duration

## Installation
Download and run `cargo install --path .`, then add `exec catnip` to your sway config, or similar for your system.

## Controls
```
$ catnip # Starts the program in the background
$ catnip enable # send the enable signal
$ catnip timer <length>
See catnip -h for details
```

# TODO
Send as signal on 'minutes remaining' change - this is waiting for me to find a use for it.
