#!/usr/bin/env bash
# List (and optionally delete) orphaned SiqodOS CI cloud resources tagged/labeled `siqod-ci=1`
# across GCE and AWS EC2.
#
# Dry-run is the DEFAULT: without `--delete`, nothing is modified or deleted.
# Pass `DRY_RUN=1` (or `--plan`) to print discovery commands without even invoking cloud CLIs.
#
# Required environment variables per provider:
#   GCE: GCP_PROJECT (optional: GCP_ZONE to restrict instance/disk queries, GCS_BUCKET for tarballs)
#   AWS: AWS_REGION
#
# Usage:
#   bash os/tools/cloud/janitor.sh --provider gce|aws|all [--delete] [--plan]
set -euo pipefail

PROVIDER="all"
DO_DELETE=0
PLAN_ONLY="${DRY_RUN:-0}"
TAG_KEY="siqod-ci"
TAG_VAL="1"

usage() {
  sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    -h|--help)
      usage
      exit 0
      ;;
    --provider)
      [ "$#" -ge 2 ] || { echo "ERR: --provider requires gce|aws|all" >&2; exit 2; }
      PROVIDER="$2"
      shift 2
      ;;
    --delete)
      DO_DELETE=1
      shift
      ;;
    --dry-run)
      DO_DELETE=0
      shift
      ;;
    --plan)
      PLAN_ONLY=1
      shift
      ;;
    *)
      echo "ERR: unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

case "$PROVIDER" in
  gce|aws|all) ;;
  *)
    echo "ERR: --provider must be one of: gce, aws, all (got: $PROVIDER)" >&2
    exit 2
    ;;
esac

# Dry-run is default; --plan also prevents any deletion.
if [ "$PLAN_ONLY" = "1" ]; then
  DO_DELETE=0
fi

print_cmd() {
  local prefix="$1"
  shift
  printf '%s' "$prefix"
  printf ' %q' "$@"
  printf '\n'
}

exec_or_dry() {
  if [ "$DO_DELETE" -eq 1 ]; then
    print_cmd "[DELETE]" "$@"
    "$@"
  else
    print_cmd "[DRY_RUN]" "$@"
  fi
}

janitor_gce() {
  echo "=== GCE janitor (${TAG_KEY}=${TAG_VAL}, mode=$([ "$DO_DELETE" -eq 1 ] && echo DELETE || echo DRY_RUN)) ==="
  if [ -z "${GCP_PROJECT:-}" ]; then
    echo "ERR: GCP_PROJECT is required for GCE janitor" >&2
    return 2
  fi

  local zone_args=()
  if [ -n "${GCP_ZONE:-}" ]; then
    zone_args=(--zones="$GCP_ZONE")
  fi

  if [ "$PLAN_ONLY" = "1" ]; then
    print_cmd "[PLAN]" gcloud compute instances list --project="$GCP_PROJECT" "${zone_args[@]}" --filter="labels.${TAG_KEY}=${TAG_VAL}" --format="value(name,zone)"
    print_cmd "[PLAN]" gcloud compute disks list --project="$GCP_PROJECT" "${zone_args[@]}" --filter="labels.${TAG_KEY}=${TAG_VAL}" --format="value(name,zone)"
    print_cmd "[PLAN]" gcloud compute images list --project="$GCP_PROJECT" --no-standard-images --filter="labels.${TAG_KEY}=${TAG_VAL}" --format="value(name)"
    if [ -n "${GCS_BUCKET:-}" ]; then
      local b="${GCS_BUCKET#gs://}"
      b="${b%%/*}"
      print_cmd "[PLAN]" gcloud storage ls "gs://${b}/siqod-ci-*.tar.gz" --project="$GCP_PROJECT"
    fi
    return 0
  fi

  if ! command -v gcloud >/dev/null 2>&1; then
    echo "ERR: gcloud CLI not found in PATH" >&2
    return 10
  fi

  local name zone
  while read -r name zone; do
    [ -n "$name" ] || continue
    echo "  found GCE instance: $name ($zone)"
    exec_or_dry gcloud compute instances delete "$name" --project="$GCP_PROJECT" --zone="$zone" --quiet
  done < <(gcloud compute instances list --project="$GCP_PROJECT" "${zone_args[@]}" \
      --filter="labels.${TAG_KEY}=${TAG_VAL}" --format="value(name,zone)")

  while read -r name zone; do
    [ -n "$name" ] || continue
    echo "  found GCE disk: $name ($zone)"
    exec_or_dry gcloud compute disks delete "$name" --project="$GCP_PROJECT" --zone="$zone" --quiet
  done < <(gcloud compute disks list --project="$GCP_PROJECT" "${zone_args[@]}" \
      --filter="labels.${TAG_KEY}=${TAG_VAL}" --format="value(name,zone)")

  while read -r name; do
    [ -n "$name" ] || continue
    echo "  found GCE image: $name"
    exec_or_dry gcloud compute images delete "$name" --project="$GCP_PROJECT" --quiet
  done < <(gcloud compute images list --project="$GCP_PROJECT" --no-standard-images \
      --filter="labels.${TAG_KEY}=${TAG_VAL}" --format="value(name)")

  if [ -n "${GCS_BUCKET:-}" ]; then
    local b="${GCS_BUCKET#gs://}"
    b="${b%%/*}"
    local obj
    while read -r obj; do
      [ -n "$obj" ] || continue
      echo "  found GCS object: $obj"
      exec_or_dry gcloud storage rm "$obj" --project="$GCP_PROJECT"
    done < <(gcloud storage ls "gs://${b}/siqod-ci-*.tar.gz" --project="$GCP_PROJECT" 2>/dev/null || true)
  fi
}

janitor_aws() {
  echo "=== AWS janitor (${TAG_KEY}=${TAG_VAL}, mode=$([ "$DO_DELETE" -eq 1 ] && echo DELETE || echo DRY_RUN)) ==="
  if [ -z "${AWS_REGION:-}" ]; then
    echo "ERR: AWS_REGION is required for AWS janitor" >&2
    return 2
  fi

  if [ "$PLAN_ONLY" = "1" ]; then
    print_cmd "[PLAN]" aws ec2 describe-instances --region "$AWS_REGION" --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" "Name=instance-state-name,Values=pending,running,stopping,stopped" --query "Reservations[].Instances[].InstanceId" --output text
    print_cmd "[PLAN]" aws ec2 describe-images --region "$AWS_REGION" --owners self --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" --query "Images[].ImageId" --output text
    print_cmd "[PLAN]" aws ec2 describe-snapshots --region "$AWS_REGION" --owner-ids self --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" --query "Snapshots[].SnapshotId" --output text
    print_cmd "[PLAN]" aws ec2 describe-volumes --region "$AWS_REGION" --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" "Name=status,Values=available" --query "Volumes[].VolumeId" --output text
    return 0
  fi

  if ! command -v aws >/dev/null 2>&1; then
    echo "ERR: aws CLI not found in PATH" >&2
    return 10
  fi

  local id
  for id in $(aws ec2 describe-instances --region "$AWS_REGION" \
      --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" "Name=instance-state-name,Values=pending,running,stopping,stopped" \
      --query "Reservations[].Instances[].InstanceId" --output text); do
    [ -n "$id" ] && [ "$id" != "None" ] || continue
    echo "  found EC2 instance: $id"
    exec_or_dry aws ec2 terminate-instances --region "$AWS_REGION" --instance-ids "$id"
  done

  for id in $(aws ec2 describe-images --region "$AWS_REGION" --owners self \
      --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" \
      --query "Images[].ImageId" --output text); do
    [ -n "$id" ] && [ "$id" != "None" ] || continue
    echo "  found EC2 AMI: $id"
    exec_or_dry aws ec2 deregister-image --region "$AWS_REGION" --image-id "$id"
  done

  for id in $(aws ec2 describe-snapshots --region "$AWS_REGION" --owner-ids self \
      --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" \
      --query "Snapshots[].SnapshotId" --output text); do
    [ -n "$id" ] && [ "$id" != "None" ] || continue
    echo "  found EBS snapshot: $id"
    exec_or_dry aws ec2 delete-snapshot --region "$AWS_REGION" --snapshot-id "$id"
  done

  for id in $(aws ec2 describe-volumes --region "$AWS_REGION" \
      --filters "Name=tag:${TAG_KEY},Values=${TAG_VAL}" "Name=status,Values=available" \
      --query "Volumes[].VolumeId" --output text); do
    [ -n "$id" ] && [ "$id" != "None" ] || continue
    echo "  found available EBS volume: $id"
    exec_or_dry aws ec2 delete-volume --region "$AWS_REGION" --volume-id "$id"
  done
}

RC=0
if [ "$PROVIDER" = "gce" ] || [ "$PROVIDER" = "all" ]; then
  janitor_gce || RC=$?
fi
if [ "$PROVIDER" = "aws" ] || [ "$PROVIDER" = "all" ]; then
  janitor_aws || RC=$?
fi
exit "$RC"
