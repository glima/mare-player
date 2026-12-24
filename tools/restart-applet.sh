#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
#
# Has the panel run the applet that was just installed, in place of the one
# it has been running, without the panel itself being restarted: whatever
# else is on the panel goes on as it was.
#
# The panel starts each of its applets as a process of its own, and starts
# one again when it ends other than well. An applet that is told to end
# (SIGTERM) ends by that signal, which is no good end, so the panel starts
# it again at once: from the program that is installed by then. The one
# that was running goes on running the program it was started from, however
# that was written over, until then.
#
# What was playing stops with the applet that played it.
#
# Run by `just install`, and by hand as `just restart`. Only the applets the
# panel runs are told to end: the processes the panel of whoever asked
# started, that run the installed program. One run from the source tree,
# and one that only passes a `tidal://` sign-in link on to the applet, are
# not the panel's and are left alone; so is the standalone window, which is
# another program. The panel is never restarted from here.
#
# What an applet was started with does not say whose it is: the panel
# starts one with the words of its desktop entry's `Exec` as they stand,
# so this one runs as `cosmic-applet-mare %u`.
#
#   restart-applet.sh PROGRAM APPID
#
# PROGRAM is where the applet is installed, and APPID what the panel knows
# it by.

set -eu

say() { printf 'applet: %s\n' "$*"; }

if [ $# -ne 2 ]; then
    say "usage: $0 PROGRAM APPID" >&2
    exit 2
fi
program=$1
appid=$2

# Installing is done as root, and the applet is not root's: it is whoever
# asked for it.
user=${SUDO_USER:-$(id -un)}
uid=$(id -u "$user")
home=$(getent passwd "$user" | cut -d: -f6)

# The applets the panel runs, by their process numbers, on one line: the
# processes their panel started that run the installed program. A program
# that was written over while it ran is still what its process runs, and
# is said to be deleted.
panel=cosmic-panel
running() {
    panels=$(pgrep -u "$uid" -x "$panel" 2>/dev/null | paste -sd, -)
    [ -n "$panels" ] || return 0
    for process in $(pgrep -u "$uid" -P "$panels" 2>/dev/null); do
        runs=$(readlink "/proc/$process/exe" 2>/dev/null) || continue
        case $runs in
            "$program" | "$program (deleted)") printf '%s ' "$process" ;;
        esac
    done
}

on_the_panel() {
    grep -qs "$appid" "$home"/.config/cosmic/com.system76.CosmicPanel*/v1/plugins_* 2>/dev/null
}

old=$(running)
if [ -z "$old" ]; then
    if on_the_panel; then
        say "it is on the panel, but the panel is not running it, so there was none to start again. The panel starts it when the panel next starts: log out and in."
    else
        say "it is not on the panel. Add Maré Player there from COSMIC Settings > Desktop > Panel > Applets."
    fi
    exit 0
fi

# shellcheck disable=SC2086 # one word for each process
kill $old 2>/dev/null || true

# The panel starts it again within a moment; a machine that is busy takes
# longer. Ten seconds, looked at twice a second.
looked=0
while [ "$looked" -lt 20 ]; do
    sleep 0.5
    for process in $(running); do
        case " $old " in
            *" $process "*) ;;
            *)
                say "the panel now runs the one just installed."
                exit 0
                ;;
        esac
    done
    looked=$((looked + 1))
done

say "it was told to end, and the panel did not start it again within ten seconds. Log out and in to have it back."
