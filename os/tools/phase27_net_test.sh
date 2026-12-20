#!/usr/bin/env bash
# Single-command Phase 27 (I4: Ring 3 DHCPv4 client, kernel netcfg, HTTP & TLS 1.3 HTTPS GET) QEMU+OVMF harness.
# Verifies:
#   1. Ring 3 `dhcp`: 4-way DISCOVER/OFFER/REQUEST/ACK against QEMU SLIRP DHCP -> `DHCP_OK ip=10.0.2.15 gw=10.0.2.2 dns=10.0.2.3`
#   2. `ip`, `ping`, `dns`, `tcp` all reading live `netcfg` (no hardcoded addresses)
#   3. Ring 3 `httpget` plain HTTP GET over the NIC TCP to host Python `http.server` with exact SHA-256 body check
#   4. Ring 3 `httpget` TLS 1.3 HTTPS GET over the NIC TCP to host Python `ssl` server with test-only CA in ESP slot 41 + exact SHA-256 body check
#   5. Strict TLS verification negative tests: production mode (no test CA) rejects self-signed cert; wrong hostname rejected
#   6. Capability negative test: `sec_nocap` denied ops 85..90 (`SEC_NOCAP_DENIED_OK`)
set -u

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"

if [ "${SIQ_SKIP_ROOT_CHECK:-0}" != "1" ] && [ ! -d /root/.siq ]; then
  echo "ERR: /root/.siq directory missing (set SIQ_SKIP_ROOT_CHECK=1 to override)" >&2
  exit 10
fi

QEMU_BIN="${QEMU_BIN:-/usr/bin/qemu-system-x86_64}"
OVMF_CODE="${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE_4M.fd}"
OVMF_VARS="${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS_4M.fd}"
LOCK_FILE="${SIQ_QEMU_LOCK:-/root/linux-slot.lock}"
LOCK_WAIT="${SIQ_QEMU_LOCK_WAIT:-900}"
QEMU_TIMEOUT="${SIQ_QEMU_TIMEOUT:-180}"

if [ -n "${SIQ:-}" ]; then
  SIQ_BIN="$SIQ"
elif [ -x "$REPO_ROOT/bin/siq" ]; then
  SIQ_BIN="$REPO_ROOT/bin/siq"
elif [ -x "$REPO_ROOT/bin/siq.exe" ]; then
  SIQ_BIN="$REPO_ROOT/bin/siq.exe"
else
  echo "ERR: siq compiler not found (set SIQ=/path/to/siq)" >&2
  exit 10
fi

for req in "$QEMU_BIN" "$OVMF_CODE" "$OVMF_VARS"; do
  if [ ! -e "$req" ]; then
    echo "ERR: missing prerequisite $req" >&2
    exit 10
  fi
done

to_compiler_path() {
  case "$SIQ_BIN" in
    *.exe) wslpath -w "$1" ;;
    *) printf '%s' "$1" ;;
  esac
}

TMP="$(mktemp -d)"
ECHO_PID=""
HTTP_PID=""
HTTPS_PID=""
cleanup() {
  for p in "$ECHO_PID" "$HTTP_PID" "$HTTPS_PID"; do
    if [ -n "$p" ]; then
      kill "$p" 2>/dev/null || true
      wait "$p" 2>/dev/null || true
    fi
  done
  rm -rf "$TMP" 2>/dev/null || true
}
trap cleanup EXIT

echo "[1/5] Building Ring 3 ELF64s (init, shell, ping, dns, tcp, dhcp, httpget, sec_nocap, sec_bad, hello) and kernel EFI..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/init_sup")" \
  --target x86_64-none --base 0x8000400000 \
  -o "$(to_compiler_path "$TMP/init.elf")" || exit 11

for prog in shell ping dns tcp_cli dhcp httpget sec_bad hello_user sec_nocap; do
  "$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/user/${prog}.sq")" \
    --target x86_64-none --base 0x8000400000 \
    -o "$(to_compiler_path "$TMP/${prog}.elf")" || exit 11
done

"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/kernel")" \
  --target uefi-x86_64 \
  -o "$(to_compiler_path "$TMP/KERNELX64.EFI")" || exit 11

bash "$REPO_ROOT/os/tools/mkdisk.sh" "$TMP/disk.img" \
  "init=$TMP/init.elf" "shell=$TMP/shell.elf" \
  "ping=$TMP/ping.elf" "dns=$TMP/dns.elf" "tcp=$TMP/tcp_cli.elf" \
  "dhcp=$TMP/dhcp.elf" "httpget=$TMP/httpget.elf" \
  "sec_bad=$TMP/sec_bad.elf" "hello=$TMP/hello_user.elf" \
  "sec_nocap=$TMP/sec_nocap.elf" || exit 11

echo "[2/5] Generating test-only self-signed ECDSA P-256 certificate (IP:10.0.2.2) and preparing ESP..."
cat > "$TMP/openssl.cnf" << 'EOF'
[req]
distinguished_name = dn
x509_extensions = v3_ext
prompt = no

[dn]
CN = 10.0.2.2

[v3_ext]
subjectAltName = IP:10.0.2.2,DNS:localhost
basicConstraints = CA:TRUE
keyUsage = digitalSignature,keyCertSign
EOF

openssl ecparam -name prime256v1 -genkey -noout -out "$TMP/testca.key" 2>/dev/null || exit 12
openssl req -new -x509 -key "$TMP/testca.key" -out "$TMP/testca.pem" -days 7 -sha256 -config "$TMP/openssl.cnf" 2>/dev/null || exit 12
openssl x509 -in "$TMP/testca.pem" -outform DER -out "$TMP/testca.der" 2>/dev/null || exit 12

mkdir -p "$TMP/esp/EFI/BOOT" "$TMP/esp/SQDIR001"
: > "$TMP/esp/SQDIR001/BOOTLOG.OFF"  # QEMU fat:rw: damages other files when the guest creates one (BOOTLOG.TXT)
cp "$TMP/KERNELX64.EFI" "$TMP/esp/EFI/BOOT/BOOTX64.EFI"
cp "$TMP/init.elf" "$TMP/esp/SQDIR001/init.elf"
cp "$TMP/shell.elf" "$TMP/esp/SQDIR001/shell.elf"
cp "$TMP/ping.elf" "$TMP/esp/SQDIR001/ping.elf"
cp "$TMP/dns.elf" "$TMP/esp/SQDIR001/dns.elf"
cp "$TMP/tcp_cli.elf" "$TMP/esp/SQDIR001/tcp.elf"
cp "$TMP/dhcp.elf" "$TMP/esp/SQDIR001/dhcp.elf"
cp "$TMP/httpget.elf" "$TMP/esp/SQDIR001/httpget.elf"
cp "$TMP/sec_bad.elf" "$TMP/esp/SQDIR001/sec_bad.elf"
cp "$TMP/hello_user.elf" "$TMP/esp/SQDIR001/hello.elf"
cp "$TMP/sec_nocap.elf" "$TMP/esp/SQDIR001/sec_nocap.elf"
# Test-only CA DER placed in ESP slot 41 (never in production images)
cp "$TMP/testca.der" "$TMP/esp/SQDIR001/testca.der"
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"

echo "[3/5] Starting host TCP echo (:18080), Python HTTP (:18081), and Python TLS 1.3 HTTPS (:18443) servers..."
"$SIQ_BIN" build "$(to_compiler_path "$REPO_ROOT/os/tools/tcp_echo_srv.sq")" \
  --target linux -o "$(to_compiler_path "$TMP/tcp_echo_srv")" || exit 12
chmod +x "$TMP/tcp_echo_srv"

mkdir -p "$TMP/www"
printf 'SiqodOS Phase 27 HTTP payload verified over the NIC TCP!\n' > "$TMP/www/hello"
printf 'SiqodOS Phase 27 TLS 1.3 HTTPS secret payload verified with strict X.509!\n' > "$TMP/www/secret"
HTTP_SHA="$(sha256sum "$TMP/www/hello" | awk '{print $1}')"
HTTPS_SHA="$(sha256sum "$TMP/www/secret" | awk '{print $1}')"
HTTP_LEN="$(stat -c%s "$TMP/www/hello")"
HTTPS_LEN="$(stat -c%s "$TMP/www/secret")"


cat > "$TMP/https_srv.py" << 'EOF'
import http.server, ssl, sys, functools
www_dir, cert, key, port = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4])
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=www_dir)
httpd = http.server.HTTPServer(("127.0.0.1", port), handler)
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.minimum_version = ssl.TLSVersion.TLSv1_3
ctx.load_cert_chain(certfile=cert, keyfile=key)
httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
httpd.serve_forever()
EOF
# The echo server answers one connection and exits: every run (one per NIC) starts all three servers again.
start_servers() {
  for p in "$ECHO_PID" "$HTTP_PID" "$HTTPS_PID"; do
    if [ -n "$p" ]; then
      kill "$p" 2>/dev/null || true
      wait "$p" 2>/dev/null || true
    fi
  done
  "$TMP/tcp_echo_srv" > "$TMP/echo.log" 2>&1 &
  ECHO_PID=$!
  python3 -u -m http.server 18081 --bind 127.0.0.1 --directory "$TMP/www" > "$TMP/http.log" 2>&1 &
  HTTP_PID=$!
  python3 -u "$TMP/https_srv.py" "$TMP/www" "$TMP/testca.pem" "$TMP/testca.key" 18443 > "$TMP/https.log" 2>&1 &
  HTTPS_PID=$!
  sleep 1
}

exec 9>"$LOCK_FILE"
flock -w "$LOCK_WAIT" 9 || { echo "ERR: flock timeout on $LOCK_FILE" >&2; exit 13; }

wait_for_ready_count() {
  local log="$1"
  local want="$2"
  local i=0
  while [ "$i" -lt 900 ]; do
    local c
    c=$(grep -c "SHELL_READY" "$log" 2>/dev/null || true)
    if [ "$c" -ge "$want" ]; then
      return 0
    fi
    sleep 0.1
    i=$((i + 1))
  done
  return 1
}

send_cmd_line() {
  local line="$1"
  local len=${#line}
  local idx=0
  while [ "$idx" -lt "$len" ]; do
    local ch="${line:$idx:1}"
    local key=""
    case "$ch" in
      " ") key="spc" ;;
      ".") key="dot" ;;
      "/") key="slash" ;;
      "-") key="minus" ;;
      "_") key="shift-minus" ;;
      [a-z0-9]) key="$ch" ;;
      *) echo "ERR: unsupported char '$ch'" >&2; return 1 ;;
    esac
    printf 'sendkey %s\n' "$key"
    sleep 0.04
    idx=$((idx + 1))
  done
  printf 'sendkey ret\n'
}

# The same run on both NICs of the kernel (`net_live.LiveNic`): VirtIO-net and the Intel 82574L (`-device e1000e`)
for NIC in virtio e1000e; do
if [ "$NIC" = "virtio" ]; then
  NIC_DEV=(-device virtio-net-pci,netdev=n0,disable-modern=on)
else
  NIC_DEV=(-device e1000e,netdev=n0,romfile=)
fi
echo "[4/5] Booting QEMU (-netdev user, $NIC card) and running DHCP -> IP -> PING -> DNS -> TCP -> HTTP -> HTTPS -> negative checks..."
start_servers
rm -f "$TMP/mon.in" "$TMP/mon.out"
mkfifo "$TMP/mon.in" "$TMP/mon.out"
cp "$OVMF_VARS" "$TMP/ovmf_vars.fd"
LOG="$TMP/boot_$NIC.log"
: > "$LOG"
timeout "$QEMU_TIMEOUT" "$QEMU_BIN" \
  -machine q35 -m 512M -smp 4 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$TMP/ovmf_vars.fd" \
  -drive format=raw,file=fat:rw:"$TMP/esp" \
  -drive id=d0,file="$TMP/disk.img",format=raw,if=none \
  -device virtio-blk-pci,drive=d0,disable-modern=on \
  -netdev user,id=n0 \
  "${NIC_DEV[@]}" \
  -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
  -vga std -display none \
  -serial file:"$LOG" \
  -monitor pipe:"$TMP/mon" \
  -no-reboot < /dev/null > "$TMP/qemu.out" 2>&1 &
QPID=$!
exec 8<"$TMP/mon.out"
exec 3>"$TMP/mon.in"

cmds=(
  "dhcp"
  "ip"
  "ping"
  "dns"
  "tcp"
  "httpget http 18081 /hello"
  "httpget https-testca 18443 /secret insecure-time"
  "httpget https-testca 18443 /secret"
  "httpget https 18443 /secret"
  "httpget https-badhost 18443 /secret insecure-time"
  "run sec_nocap"
  "exit 24"
)

ready=1
for cmd in "${cmds[@]}"; do
  if ! wait_for_ready_count "$LOG" "$ready"; then
    echo "FAIL: timed out waiting for SHELL_READY #$ready before '$cmd'" >&2
    cat "$TMP/qemu.out" >&2
    cat "$LOG" >&2
    exec 3>&-
    exec 8<&-
    kill "$QPID" 2>/dev/null || true
    exit 20
  fi
  send_cmd_line "$cmd" >&3
  ready=$((ready + 1))
done
exec 3>&-
exec 8<&-

wait "$QPID"
RC=$?
if [ "$RC" -ne 49 ]; then
  echo "FAIL: QEMU exited with $RC (expected 49)" >&2
  cat "$LOG" >&2
  exit 21
fi

echo "[5/5] ($NIC) Verifying Phase 27 markers and SHA-256 digests..."
FAIL=0
check_line() {
  if ! grep -qF -- "$1" "$LOG"; then
    echo "FAIL: missing marker: $1" >&2
    FAIL=1
  else
    echo "  PASS: $1"
  fi
}

check_line "DHCP_OK ip=10.0.2.15 gw=10.0.2.2 dns=10.0.2.3"
check_line "IP_OK:10.0.2.15/24 gw=10.0.2.2"
check_line "PING_ELF_OK"
check_line "DNS_ELF_OK"
check_line "TCP_ECHO_ELF_OK"
check_line "HTTP_GET_OK status=200 bytes=${HTTP_LEN} sha256=${HTTP_SHA}"
check_line "HTTPS_GET_OK status=200 bytes=${HTTPS_LEN} sha256=${HTTPS_SHA}"
check_line "HTTPS_CERT_ERR:cert:no_trusted_time"
check_line "HTTPS_CERT_ERR:cert:empty_trust_store"
check_line "HTTPS_CERT_ERR:cert:hostname_mismatch"
check_line "SEC_NOCAP_DENIED_OK"

if [ "$FAIL" -ne 0 ]; then
  echo "---- SERIAL LOG ----" >&2
  cat "$LOG" >&2
  echo "---- HTTPS SERVER LOG ----" >&2
  cat "$TMP/https.log" >&2
  exit 22
fi

echo "  PASS: Phase 27 on the $NIC card"
done
echo "PASS: Phase 27 end-to-end networking (DHCPv4, netcfg, DNS, TCP, HTTP, TLS 1.3 HTTPS + strict X.509 + sec_nocap) verified!"
exit 0
