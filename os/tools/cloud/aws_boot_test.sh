#!/usr/bin/env bash
# Boot-test a SiqodOS UEFI raw disk image on AWS EC2 and collect serial console output.
#
# Wraps `coldsnap` and `aws ec2` commands:
#   1. Upload raw disk image (disk.raw) as an EBS snapshot via `coldsnap upload`.
#   2. Tag the snapshot with `siqod-ci=1`.
#   3. Register a UEFI HVM AMI (`aws ec2 register-image --boot-mode uefi`).
#   4. Launch a `t3.nano` instance with no public IP (`--no-associate-public-ip-address`)
#      and tag `siqod-ci=1`.
#   5. Poll `aws ec2 get-console-output --latest` until the pure-ASCII boot marker
#      (default: SHELL_READY) appears, or timeout/max polls is reached.
#   6. On ANY exit (success, failure, SIGINT, SIGTERM), terminate instance, deregister AMI,
#      and delete EBS snapshot.
#
# Required environment variables (no hardcoded account, region, or credentials):
#   AWS_REGION    AWS region (e.g. us-east-1)
#
# Optional environment variables:
#   AWS_RAW_IMAGE           Path to disk.raw (default: ./disk.raw)
#   AWS_INSTANCE_TYPE       EC2 instance type (default: t3.nano)
#   AWS_SUBNET_ID           Optional VPC subnet ID (if omitted, uses default VPC)
#   AWS_BOOT_MARKER         Single-line pure-ASCII completion marker (default: SHELL_READY)
#   AWS_TIMEOUT_SECS        Overall polling timeout in seconds (default: 300)
#   AWS_MAX_POLLS           Maximum console poll attempts (default: 60)
#   AWS_POLL_INTERVAL_SECS  Seconds between console polls (default: 5)
#   AWS_SERIAL_LOG          Output file for pure-ASCII console log (default: ./aws-console.log)
#   AWS_RUN_ID              Resource name suffix (default: siqod-ci-<UTC>-<pid>)
#   DRY_RUN                 Set to 1 to print commands without executing them (default: 0)
#
# Usage:
#   AWS_REGION=... bash os/tools/cloud/aws_boot_test.sh [--dry-run] [--image PATH]
set -euo pipefail

DRY_RUN="${DRY_RUN:-0}"
RAW_IMAGE="${AWS_RAW_IMAGE:-./disk.raw}"
INSTANCE_TYPE="${AWS_INSTANCE_TYPE:-t3.nano}"
SUBNET_ID="${AWS_SUBNET_ID:-}"
BOOT_MARKER="${AWS_BOOT_MARKER:-SHELL_READY}"
TIMEOUT_SECS="${AWS_TIMEOUT_SECS:-300}"
MAX_POLLS="${AWS_MAX_POLLS:-60}"
POLL_INTERVAL="${AWS_POLL_INTERVAL_SECS:-5}"
SERIAL_LOG="${AWS_SERIAL_LOG:-./aws-console.log}"

usage() {
  sed -n '2,31p' "$0" | sed 's/^# \{0,1\}//'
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
    --image)
      [ "$#" -ge 2 ] || { echo "ERR: --image requires a path" >&2; exit 2; }
      RAW_IMAGE="$2"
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

if [ -z "${AWS_REGION:-}" ]; then
  echo "ERR: required environment variable AWS_REGION is not set" >&2
  exit 2
fi

RUN_ID="${AWS_RUN_ID:-siqod-ci-$(date -u +%Y%m%d%H%M%S)-$$}"
RUN_ID="$(printf '%s' "$RUN_ID" | tr '[:upper:]' '[:lower:]' | tr -cd 'a-z0-9-')"
AMI_NAME="${RUN_ID}-uefi"

if [ "$DRY_RUN" != "1" ]; then
  for tool in coldsnap aws; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      echo "ERR: $tool CLI not found in PATH" >&2
      exit 10
    fi
  done
  if [ ! -f "$RAW_IMAGE" ]; then
    echo "ERR: raw disk image not found: $RAW_IMAGE" >&2
    exit 2
  fi
fi

print_dry() {
  printf '[DRY_RUN]'
  printf ' %q' "$@"
  printf '\n'
}

SNAPSHOT_ID=""
AMI_ID=""
INSTANCE_ID=""

cleanup() {
  local rc=$?
  set +e
  echo "[cleanup] tearing down AWS resources for ${RUN_ID}..." >&2
  if [ "$DRY_RUN" = "1" ]; then
    print_dry aws ec2 terminate-instances --region "$AWS_REGION" --instance-ids "<INSTANCE_ID>"
    print_dry aws ec2 wait instance-terminated --region "$AWS_REGION" --instance-ids "<INSTANCE_ID>"
    print_dry aws ec2 deregister-image --region "$AWS_REGION" --image-id "<AMI_ID>"
    print_dry aws ec2 delete-snapshot --region "$AWS_REGION" --snapshot-id "<SNAPSHOT_ID>"
    exit "$rc"
  fi
  if [ -n "$INSTANCE_ID" ]; then
    aws ec2 terminate-instances --region "$AWS_REGION" --instance-ids "$INSTANCE_ID" >/dev/null
    aws ec2 wait instance-terminated --region "$AWS_REGION" --instance-ids "$INSTANCE_ID" >/dev/null
  fi
  if [ -n "$AMI_ID" ]; then
    aws ec2 deregister-image --region "$AWS_REGION" --image-id "$AMI_ID" >/dev/null
  fi
  if [ -n "$SNAPSHOT_ID" ]; then
    aws ec2 delete-snapshot --region "$AWS_REGION" --snapshot-id "$SNAPSHOT_ID" >/dev/null
  fi
  exit "$rc"
}
trap cleanup EXIT INT TERM

echo "[1/4] Uploading raw disk snapshot via coldsnap..."
if [ "$DRY_RUN" = "1" ]; then
  print_dry coldsnap --region "$AWS_REGION" upload "$RAW_IMAGE" --description "siqod-ci ${RUN_ID}"
  SNAPSHOT_ID="<SNAPSHOT_ID>"
  print_dry aws ec2 create-tags --region "$AWS_REGION" --resources "$SNAPSHOT_ID" \
    --tags "Key=siqod-ci,Value=1" "Key=siqod-run,Value=${RUN_ID}" "Key=Name,Value=${RUN_ID}"
else
  SNAPSHOT_ID="$(coldsnap --region "$AWS_REGION" upload "$RAW_IMAGE" --description "siqod-ci ${RUN_ID}" | tail -n 1 | tr -d '[:space:]')"
  if [ -z "$SNAPSHOT_ID" ]; then
    echo "ERR: coldsnap did not return a snapshot ID" >&2
    exit 1
  fi
  aws ec2 create-tags --region "$AWS_REGION" --resources "$SNAPSHOT_ID" \
    --tags "Key=siqod-ci,Value=1" "Key=siqod-run,Value=${RUN_ID}" "Key=Name,Value=${RUN_ID}" >/dev/null
fi

echo "[2/4] Registering UEFI AMI ${AMI_NAME} from ${SNAPSHOT_ID}..."
REGISTER_ARGS=(
  aws ec2 register-image
  --region "$AWS_REGION"
  --name "$AMI_NAME"
  --architecture x86_64
  --boot-mode uefi
  --virtualization-type hvm
  --ena-support
  --root-device-name /dev/xvda
  --block-device-mappings "DeviceName=/dev/xvda,Ebs={SnapshotId=${SNAPSHOT_ID},VolumeType=gp3,DeleteOnTermination=true}"
  --tag-specifications "ResourceType=image,Tags=[{Key=siqod-ci,Value=1},{Key=siqod-run,Value=${RUN_ID}}]"
  --query ImageId
  --output text
)
if [ "$DRY_RUN" = "1" ]; then
  print_dry "${REGISTER_ARGS[@]}"
  AMI_ID="<AMI_ID>"
else
  AMI_ID="$("${REGISTER_ARGS[@]}" | tr -d '[:space:]')"
  if [ -z "$AMI_ID" ]; then
    echo "ERR: register-image did not return an AMI ID" >&2
    exit 1
  fi
fi

echo "[3/4] Launching EC2 instance (${INSTANCE_TYPE}) from ${AMI_ID}..."
RUN_ARGS=(
  aws ec2 run-instances
  --region "$AWS_REGION"
  --image-id "$AMI_ID"
  --instance-type "$INSTANCE_TYPE"
  --count 1
  --no-associate-public-ip-address
  --tag-specifications
  "ResourceType=instance,Tags=[{Key=siqod-ci,Value=1},{Key=siqod-run,Value=${RUN_ID}},{Key=Name,Value=${RUN_ID}}]"
  "ResourceType=volume,Tags=[{Key=siqod-ci,Value=1},{Key=siqod-run,Value=${RUN_ID}}]"
  --query "Instances[0].InstanceId"
  --output text
)
if [ -n "$SUBNET_ID" ]; then
  RUN_ARGS+=(--subnet-id "$SUBNET_ID")
fi
if [ "$DRY_RUN" = "1" ]; then
  print_dry "${RUN_ARGS[@]}"
  INSTANCE_ID="<INSTANCE_ID>"
else
  INSTANCE_ID="$("${RUN_ARGS[@]}" | tr -d '[:space:]')"
  if [ -z "$INSTANCE_ID" ]; then
    echo "ERR: run-instances did not return an instance ID" >&2
    exit 1
  fi
fi

echo "[4/4] Polling EC2 console output (--latest) for marker '${BOOT_MARKER}' (timeout=${TIMEOUT_SECS}s, max_polls=${MAX_POLLS})..."
if [ "$DRY_RUN" = "1" ]; then
  print_dry aws ec2 get-console-output --region "$AWS_REGION" --instance-id "$INSTANCE_ID" --latest --query Output --output text
  echo "[DRY_RUN] Would poll up to ${MAX_POLLS} times (${TIMEOUT_SECS}s), write pure ASCII to ${SERIAL_LOG}, and wait for '${BOOT_MARKER}'."
  exit 0
fi

mkdir -p "$(dirname "$SERIAL_LOG")"
: > "$SERIAL_LOG"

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

  if RAW_OUT="$(aws ec2 get-console-output \
      --region "$AWS_REGION" \
      --instance-id "$INSTANCE_ID" \
      --latest \
      --query Output \
      --output text 2>/dev/null)"; then
    if [ -n "$RAW_OUT" ] && [ "$RAW_OUT" != "None" ]; then
      printf '%s\n' "$RAW_OUT" | tr -d '\r' | LC_ALL=C tr -cd '\11\12\40-\176' > "$SERIAL_LOG"
    fi
  fi

  if grep -Fq -- "$BOOT_MARKER" "$SERIAL_LOG" 2>/dev/null; then
    FOUND=1
    echo "AWS_BOOT_TEST_OK: found '${BOOT_MARKER}' after ${POLL} polls (${ELAPSED}s); log=${SERIAL_LOG}"
    break
  fi

  sleep "$POLL_INTERVAL"
done

if [ "$FOUND" -ne 1 ]; then
  echo "AWS_BOOT_TEST_FAIL: marker '${BOOT_MARKER}' not seen after ${POLL} polls; log=${SERIAL_LOG}" >&2
  tail -n 40 "$SERIAL_LOG" >&2 || true
  exit 1
fi
