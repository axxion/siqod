#!/usr/bin/env bash
# Boot-test a SiqodOS UEFI image on GCE and collect COM1 serial output.
#
# Wraps `gcloud` commands:
#   1. Upload GCE archive (os-uefi.tar.gz) to a GCS bucket.
#   2. Create a UEFI-compatible custom image (`--guest-os-features=UEFI_COMPATIBLE`).
#   3. Create an e2-micro instance with no external IP (`--no-address`) and label `siqod-ci=1`.
#   4. Incrementally poll serial port 1 (`--port=1 --start=OFFSET`) until the pure-ASCII
#      boot marker (default: SHELL_READY) appears, or timeout/max polls is reached.
#   5. On ANY exit (success, failure, SIGINT, SIGTERM), delete instance, image, and GCS object.
#
# Required environment variables (no hardcoded project, zone, bucket, or account):
#   GCP_PROJECT   GCP project ID
#   GCP_ZONE      GCP compute zone (e.g. us-central1-a)
#   GCS_BUCKET    Existing GCS bucket name (without gs:// prefix)
#
# Optional environment variables:
#   GCE_ARCHIVE             Path to os-uefi.tar.gz (default: ./os-uefi.tar.gz)
#   GCE_MACHINE_TYPE        Machine type (default: e2-micro)
#   GCE_BOOT_MARKER         Single-line pure-ASCII completion marker (default: SHELL_READY)
#   GCE_TIMEOUT_SECS        Overall polling timeout in seconds (default: 300)
#   GCE_MAX_POLLS           Maximum serial poll attempts (default: 60)
#   GCE_POLL_INTERVAL_SECS  Seconds between serial polls (default: 5)
#   GCE_SERIAL_LOG          Output file for pure-ASCII serial log (default: ./gce-serial.log)
#   GCE_RUN_ID              Resource name suffix (default: siqod-ci-<UTC>-<pid>)
#   DRY_RUN                 Set to 1 to print commands without executing them (default: 0)
#
# Usage:
#   GCP_PROJECT=... GCP_ZONE=... GCS_BUCKET=... bash os/tools/cloud/gce_boot_test.sh [--dry-run] [--archive PATH]
set -euo pipefail

DRY_RUN="${DRY_RUN:-0}"
ARCHIVE="${GCE_ARCHIVE:-./os-uefi.tar.gz}"
MACHINE_TYPE="${GCE_MACHINE_TYPE:-e2-micro}"
BOOT_MARKER="${GCE_BOOT_MARKER:-SHELL_READY}"
TIMEOUT_SECS="${GCE_TIMEOUT_SECS:-300}"
MAX_POLLS="${GCE_MAX_POLLS:-60}"
POLL_INTERVAL="${GCE_POLL_INTERVAL_SECS:-5}"
SERIAL_LOG="${GCE_SERIAL_LOG:-./gce-serial.log}"

usage() {
  sed -n '2,29p' "$0" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --dry-run)
      DRY_RUN=1
      shift
      ;;
    --archive)
      [ "$#" -ge 2 ] || { echo "ERR: --archive requires a path" >&2; exit 2; }
      ARCHIVE="$2"
      shift 2
      ;;
    --log)
      [ "$#" -ge 2 ] || { echo "ERR: --log requires a path" >&2; exit 2; }
      SERIAL_LOG="$2"
      shift 2
      ;;
    --marker)
      [ "$#" -ge 2 ] || { echo "ERR: --marker requires a string" >&2; exit 2; }
      BOOT_MARKER="$2"
      shift 2
      ;;
    --timeout)
      [ "$#" -ge 2 ] || { echo "ERR: --timeout requires seconds" >&2; exit 2; }
      TIMEOUT_SECS="$2"
      shift 2
      ;;
    --max-polls)
      [ "$#" -ge 2 ] || { echo "ERR: --max-polls requires a count" >&2; exit 2; }
      MAX_POLLS="$2"
      shift 2
      ;;
    *)
      echo "ERR: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

for var in GCP_PROJECT GCP_ZONE GCS_BUCKET; do
  if [ -z "${!var:-}" ]; then
    echo "ERR: required environment variable $var is not set" >&2
    exit 2
  fi
done

BUCKET="${GCS_BUCKET#gs://}"
BUCKET="${BUCKET%%/*}"

RUN_ID="${GCE_RUN_ID:-siqod-ci-$(date -u +%Y%m%d%H%M%S)-$$}"
# GCE resource names and label values must be lowercase alphanumeric and hyphens.
RUN_ID="$(printf '%s' "$RUN_ID" | tr '[:upper:]' '[:lower:]' | tr -cd 'a-z0-9-')"
OBJECT_NAME="${RUN_ID}.tar.gz"
GCS_URI="gs://${BUCKET}/${OBJECT_NAME}"
IMAGE_NAME="${RUN_ID}-img"
INSTANCE_NAME="${RUN_ID}-vm"

if [ "$DRY_RUN" != "1" ]; then
  if ! command -v gcloud >/dev/null 2>&1; then
    echo "ERR: gcloud CLI not found in PATH" >&2
    exit 10
  fi
  if ! command -v python3 >/dev/null 2>&1; then
    echo "ERR: python3 is required to parse GCE serial port JSON" >&2
    exit 10
  fi
  if [ ! -f "$ARCHIVE" ]; then
    echo "ERR: GCE archive not found: $ARCHIVE" >&2
    exit 2
  fi
fi

run_cmd() {
  if [ "$DRY_RUN" = "1" ]; then
    printf '[DRY_RUN]'
    printf ' %q' "$@"
    printf '\n'
    return 0
  fi
  "$@"
}

CREATED_OBJECT=0
CREATED_IMAGE=0
CREATED_INSTANCE=0

cleanup() {
  local rc=$?
  set +e
  echo "[cleanup] tearing down GCE resources for ${RUN_ID}..." >&2
  if [ "$CREATED_INSTANCE" -eq 1 ] || [ "$DRY_RUN" = "1" ]; then
    run_cmd gcloud compute instances delete "$INSTANCE_NAME" \
      --project="$GCP_PROJECT" \
      --zone="$GCP_ZONE" \
      --quiet
  fi
  if [ "$CREATED_IMAGE" -eq 1 ] || [ "$DRY_RUN" = "1" ]; then
    run_cmd gcloud compute images delete "$IMAGE_NAME" \
      --project="$GCP_PROJECT" \
      --quiet
  fi
  if [ "$CREATED_OBJECT" -eq 1 ] || [ "$DRY_RUN" = "1" ]; then
    run_cmd gcloud storage rm "$GCS_URI" \
      --project="$GCP_PROJECT"
  fi
  exit "$rc"
}
trap cleanup EXIT INT TERM

echo "[1/4] Uploading archive to ${GCS_URI}..."
run_cmd gcloud storage cp "$ARCHIVE" "$GCS_URI" --project="$GCP_PROJECT"
CREATED_OBJECT=1

echo "[2/4] Creating UEFI-compatible GCE image ${IMAGE_NAME}..."
run_cmd gcloud compute images create "$IMAGE_NAME" \
  --project="$GCP_PROJECT" \
  --source-uri="$GCS_URI" \
  --guest-os-features=UEFI_COMPATIBLE \
  --labels="siqod-ci=1,siqod-run=${RUN_ID}"
CREATED_IMAGE=1

echo "[3/4] Creating GCE instance ${INSTANCE_NAME} (${MACHINE_TYPE}, --no-address)..."
run_cmd gcloud compute instances create "$INSTANCE_NAME" \
  --project="$GCP_PROJECT" \
  --zone="$GCP_ZONE" \
  --machine-type="$MACHINE_TYPE" \
  --image="$IMAGE_NAME" \
  --no-address \
  --labels="siqod-ci=1,siqod-run=${RUN_ID}" \
  --metadata="serial-port-enable=TRUE"
CREATED_INSTANCE=1

echo "[4/4] Polling COM1 serial output for marker '${BOOT_MARKER}' (timeout=${TIMEOUT_SECS}s, max_polls=${MAX_POLLS})..."
if [ "$DRY_RUN" = "1" ]; then
  run_cmd gcloud compute instances get-serial-port-output "$INSTANCE_NAME" \
    --project="$GCP_PROJECT" \
    --zone="$GCP_ZONE" \
    --port=1 \
    --start=0 \
    --format=json
  echo "[DRY_RUN] Would poll incrementally up to ${MAX_POLLS} times (${TIMEOUT_SECS}s), write pure ASCII to ${SERIAL_LOG}, and wait for '${BOOT_MARKER}'."
  exit 0
fi

mkdir -p "$(dirname "$SERIAL_LOG")"
: > "$SERIAL_LOG"

OFFSET=0
START_TS="$(date +%s)"
POLL=0
FOUND=0

while [ "$POLL" -lt "$MAX_POLLS" ]; do
  NOW_TS="$(date +%s)"
  ELAPSED=$((NOW_TS - START_TS))
  if [ "$ELAPSED" -ge "$TIMEOUT_SECS" ]; then
    echo "ERR: timeout (${TIMEOUT_SECS}s) waiting for '${BOOT_MARKER}'" >&2
    break
  fi
  POLL=$((POLL + 1))

  if RAW_JSON="$(gcloud compute instances get-serial-port-output "$INSTANCE_NAME" \
      --project="$GCP_PROJECT" \
      --zone="$GCP_ZONE" \
      --port=1 \
      --start="$OFFSET" \
      --format=json 2>/dev/null)"; then
    NEXT_OFFSET="$(python3 - "$SERIAL_LOG" <<'PYEOF' <<<"$RAW_JSON"
import json
import sys

log_path = sys.argv[1]
raw = sys.stdin.read().strip()
if not raw:
    print("0")
    raise SystemExit(0)
data = json.loads(raw)
contents = data.get("contents") or ""
clean = "".join(ch for ch in contents.replace("\r", "") if ch in ("\t", "\n") or 32 <= ord(ch) <= 126)
if clean:
    with open(log_path, "a", encoding="ascii") as f:
        f.write(clean)
print(int(data.get("next", 0)))
PYEOF
    )"
    if [ -n "$NEXT_OFFSET" ] && [ "$NEXT_OFFSET" -gt "$OFFSET" ] 2>/dev/null; then
      OFFSET="$NEXT_OFFSET"
    fi
  fi

  if grep -Fq -- "$BOOT_MARKER" "$SERIAL_LOG" 2>/dev/null; then
    FOUND=1
    echo "GCE_BOOT_TEST_OK: found '${BOOT_MARKER}' after ${POLL} polls (${ELAPSED}s); log=${SERIAL_LOG}"
    break
  fi

  sleep "$POLL_INTERVAL"
done

if [ "$FOUND" -ne 1 ]; then
  echo "GCE_BOOT_TEST_FAIL: marker '${BOOT_MARKER}' not seen after ${POLL} polls; log=${SERIAL_LOG}" >&2
  tail -n 40 "$SERIAL_LOG" >&2 || true
  exit 1
fi
