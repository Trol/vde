#!/usr/bin/bash

for _ in $(seq 100); do
    [ -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] && break
    sleep 0.1
done

mapfile -d '' -t words < /vde/programs/vm-program
cd || exit 1
exec "${words[@]}"
