#!/bin/sh
# Linux baseline for the doom app.
#
# Unlike test_doom.sh, this script uses Weston's headless backend, so it does
# not need DRM, a display, udev, or input devices. It exercises the same
# doomgeneric/SDL2 Wayland/GLES2 path as the StarryOS test.
#
# Each scenario gets a fresh compositor: the kiosk shell does not tolerate
# repeated client connect/disconnect cycles on the headless backend.
set +e

export PATH=/usr/bin:/bin:/sbin:/usr/sbin
export XDG_RUNTIME_DIR=/tmp
export LIBSEAT_BACKEND=noop
export DISPLAY=
export TERM=dumb
chmod 0700 /tmp
rm -f /tmp/wayland-* 2>/dev/null

PASS=0
FAIL=0
WESTON_PID=""

pass() { PASS=$((PASS+1)); printf "\033[32m[PASS]\033[0m %s\n" "$*"; }
fail() { FAIL=$((FAIL+1)); printf "\033[31m[FAIL]\033[0m %s\n" "$*"; }
info() { printf "\033[33m[INFO]\033[0m %s\n" "$*"; }
hdr()  { printf "\n\033[1;33m=== %s ===\033[0m\n" "$*"; }

start_weston() {
    stop_weston
    rm -f /tmp/weston.log /tmp/weston-stderr.log /tmp/wayland-*
    LIBGL_DEBUG=verbose LIBGL_ALWAYS_SOFTWARE=1 /usr/bin/weston \
        --backend=headless-backend.so \
        --renderer=gl \
        --shell=kiosk-shell.so \
        --no-config \
        --idle-time=0 \
        --log=/tmp/weston.log \
        >/tmp/weston-stdout.log 2>/tmp/weston-stderr.log &
    WESTON_PID=$!

    for i in $(seq 1 60); do
        sleep 1
        disp=$(ls /tmp/ 2>/dev/null | grep '^wayland-[0-9]*$' | head -1)
        if [ -n "$disp" ]; then
            export WAYLAND_DISPLAY="$disp"
            return 0
        fi
        if ! kill -0 "$WESTON_PID" 2>/dev/null; then
            return 1
        fi
    done
    return 1
}

stop_weston() {
    if [ -n "$WESTON_PID" ]; then
        kill "$WESTON_PID" 2>/dev/null || true
        for i in 1 2 3 4 5; do
            kill -0 "$WESTON_PID" 2>/dev/null || break
            sleep 1
        done
        kill -9 "$WESTON_PID" 2>/dev/null || true
        wait "$WESTON_PID" 2>/dev/null || true
        WESTON_PID=""
    fi
    rm -f /tmp/wayland-* 2>/dev/null
}

hdr "L1: Weston headless compositor (GL renderer)"
if start_weston; then
    pass "L1: Wayland socket /tmp/$WAYLAND_DISPLAY"
else
    fail "L1: Weston did not create a Wayland socket"
    tail -30 /tmp/weston.log 2>&1 || true
    cat /tmp/weston-stderr.log 2>&1 || true
    stop_weston
    echo "DOOMGENERIC_TEST_FAILED"
    exit 1
fi
stop_weston

export DOOMWADPATH=/usr/share/games/doom
IWAD="/usr/share/games/doom/freedoom2.wad"
[ -f "$IWAD" ] || IWAD="/usr/share/games/doom/freedoom1.wad"

if [ ! -f "$IWAD" ]; then
    fail "no freedoom IWAD found"
    ls /usr/share/games/doom/ 2>&1
    echo "DOOMGENERIC_TEST_FAILED"
    exit 1
fi

run_variant() {
    variant="$1"
    driver="$2"
    seconds="$3"
    required="$4"
    out="/tmp/doomgeneric_${variant}_stdout.log"
    err="/tmp/doomgeneric_${variant}_stderr.log"
    rm -f "$out" "$err"

    hdr "L2: doomgeneric ($variant renderer)"
    if ! start_weston; then
        if [ "$required" -eq 1 ]; then
            fail "L2: $variant: Weston failed to start"
        else
            info "L2: $variant: Weston failed to start; diagnostic only"
        fi
        return
    fi

    SDL_RENDER_DRIVER="$driver" \
    SDL_VIDEODRIVER=wayland \
    SDL_AUDIODRIVER=dummy \
    LIBGL_ALWAYS_SOFTWARE=1 \
    SDL_RENDER_VSYNC=1 \
    /usr/bin/doomgeneric -iwad "$IWAD" -nosound \
        >"$out" 2>"$err" &
    pid=$!

    sleep 5
    if ! kill -0 "$pid" 2>/dev/null; then
        wait "$pid" 2>/dev/null
        if [ "$required" -eq 1 ]; then
            fail "L2: $variant exited early (exit=$?)"
        else
            info "L2: $variant exited early (exit=$?); diagnostic only"
        fi
        cat "$err" 2>&1
        stop_weston
        return
    fi
    if [ "$required" -eq 1 ]; then
        pass "L2: $variant process alive"
    else
        info "L2: $variant process alive (diagnostic)"
    fi

    sleep "$seconds"
    if kill -0 "$pid" 2>/dev/null; then
        if [ "$required" -eq 1 ]; then
            pass "L2: $variant survived $((seconds + 5))s"
        else
            info "L2: $variant survived $((seconds + 5))s (diagnostic)"
        fi
    else
        wait "$pid" 2>/dev/null
        if [ "$required" -eq 1 ]; then
            fail "L2: $variant exited early (exit=$?)"
        else
            info "L2: $variant exited early (exit=$?); diagnostic only"
        fi
    fi
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    stop_weston
}

run_variant software software 10 0
run_variant gl opengles2 10 1

hdr "L3: doomgeneric GL start game (-warp 1 1)"
rm -f /tmp/doom_start.out /tmp/doom_start.err
if start_weston; then
    SDL_RENDER_DRIVER=opengles2 \
    SDL_VIDEODRIVER=wayland \
    SDL_AUDIODRIVER=dummy \
    LIBGL_ALWAYS_SOFTWARE=1 \
    SDL_RENDER_VSYNC=1 \
    /usr/bin/doomgeneric -iwad "$IWAD" -nosound -warp 1 1 \
        >/tmp/doom_start.out 2>/tmp/doom_start.err &
    pid=$!
    sleep 5
    if ! kill -0 "$pid" 2>/dev/null; then
        wait "$pid" 2>/dev/null
        fail "L3: start game exited early (exit=$?)"
        cat /tmp/doom_start.err 2>&1
    else
        pass "L3: game process alive"
        sleep 15
        if kill -0 "$pid" 2>/dev/null; then
            pass "L3: game survived 20s"
        else
            wait "$pid" 2>/dev/null
            fail "L3: game exited early (exit=$?)"
        fi
    fi
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    stop_weston
else
    fail "L3: start game: Weston failed to start"
fi

hdr "L4: Diagnostic dump"
echo "--- weston log (last 30 lines) ---"
tail -30 /tmp/weston.log 2>&1 || true
echo "--- doomgeneric gl stderr ---"
cat /tmp/doomgeneric_gl_stderr.log 2>&1
echo "--- doomgeneric gl stdout ---"
cat /tmp/doomgeneric_gl_stdout.log 2>&1
echo "--- doomgeneric start-game stderr ---"
cat /tmp/doom_start.err 2>&1
echo "--- doomgeneric start-game stdout ---"
cat /tmp/doom_start.out 2>&1

hdr "SUMMARY"
echo "Passed: $PASS  Failed: $FAIL"
[ "$FAIL" -eq 0 ] && echo "DOOMGENERIC_TEST_PASSED" || echo "DOOMGENERIC_TEST_FAILED"
