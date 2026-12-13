#!/usr/bin/env bash
# Drive a real window over its control channel, as docs/control-protocol.md describes, and leave a
# picture in shots/. Needs a display, real or virtual:  bash .github/scripts/drive-window.sh
set -euo pipefail
bin="${BIN:-target/debug}"
home="$(mktemp -d)"
export XDG_DATA_HOME="$home/data" XDG_CONFIG_HOME="$home/config"
"$bin/pubcraft" --control 0 > "$home/log" 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; wait "$pid" 2>/dev/null || true; rm -rf "$home"' EXIT

port=
for _ in $(seq 120); do
  port="$(sed -n 's/.*127\.0\.0\.1:\([0-9]*\)\..*/\1/p' "$home/log" | head -1)"
  [[ -n "$port" ]] && break
  kill -0 "$pid" 2>/dev/null || { cat "$home/log"; echo "the window did not start"; exit 1; }
  sleep 0.5
done
[[ -n "$port" ]] || { cat "$home/log"; echo "the window never said which port it took"; exit 1; }

ask() { "$bin/pubcraft-cli" window "$port" "$@"; }
expect() { [[ "$1" == *"$2"* ]] || { echo "expected $2 in: $1"; exit 1; }; }

ask publication.new template=newsletter > /dev/null
ask insert.text_box text="Set by a script" x=1in y=9.9in > /dev/null
expect "$(ask publication.outline)" "Set by a script"
ask ui.run command=edit.undo > /dev/null
[[ "$(ask publication.outline)" != *"Set by a script"* ]] || { echo "undo did nothing"; exit 1; }
expect "$(ask ui.tab name=Insert)" '"tab": "Insert"'
ask publication.save path="$home/a.pubx" > /dev/null
expect "$("$bin/pubcraft-cli" info "$home/a.pubx")" '"pages": 3'
expect "$(PUBCRAFT_CONTROL_KEY=wrong "$bin/pubcraft-cli" window "$port" ui.inspect 2>&1 || true)" "unauthorized"
mkdir -p shots
ask ui.screenshot | python3 -c 'import base64, json, sys; open("shots/driven.png", "wb").write(base64.b64decode(json.load(sys.stdin)["png"]))'
[[ $(stat -c %s shots/driven.png) -gt 20000 ]] || { echo "the picture is blank"; exit 1; }
echo "the window did as it was told"
