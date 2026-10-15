#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 jlreq contributors
#
# SPDX-License-Identifier: MIT OR Apache-2.0

set -euo pipefail

say() {
  printf 'pre-push: %s\n' "$@" >&2
}

refuse() {
  say "$@"
  exit 1
}

expected_seconds="${JLREQ_PUSH_EXPECTED_SECONDS:-3600}"
budget_seconds="${JLREQ_PUSH_BUDGET_SECONDS:-7200}"
for setting in "JLREQ_PUSH_EXPECTED_SECONDS=${expected_seconds}" "JLREQ_PUSH_BUDGET_SECONDS=${budget_seconds}"; do
  if [[ ! "${setting#*=}" =~ ^[1-9][0-9]*$ ]]; then
    refuse "${setting%%=*} is '${setting#*=}', and it has to be a positive whole number of seconds"
  fi
done

head=$(git rev-parse --verify HEAD)
repository=$(git rev-parse --show-toplevel)
object='^[0-9a-f]{40}([0-9a-f]{24})?$'
seen=0

while IFS= read -r update || [[ -n "${update}" ]]; do
  read -r local_ref local_oid remote_ref remote_oid rest <<<"${update}"
  if [[ -z "${local_ref}" || -z "${local_oid}" || -z "${remote_ref}" || -z "${remote_oid}" ]]; then
    refuse "git supplied an incomplete ref update: '${update}'"
  fi
  if [[ -n "${rest}" || ! "${local_oid}" =~ ${object} || ! "${remote_oid}" =~ ${object} ]]; then
    refuse "git supplied a ref update this gate cannot read: '${update}'"
  fi
  if [[ "${local_oid}" =~ ^0+$ ]]; then
    continue
  fi
  seen=$((seen + 1))
  if [[ "${local_oid}" != "${head}" ]]; then
    refuse "${local_ref} names ${local_oid}, but the checked-out commit is ${head}" \
      "check out the exact commit being pushed, so that the commit the gate checks is the one the remote receives"
  fi
  if [[ ! "${remote_oid}" =~ ^0+$ ]]; then
    if ! git cat-file -e "${remote_oid}^{commit}" 2>/dev/null; then
      refuse "the remote's ${remote_ref} names commit ${remote_oid}, which is not present locally" \
        "fetch it, so that this update can be shown to be a fast-forward"
    fi
    if ! git merge-base --is-ancestor "${remote_oid}" "${local_oid}"; then
      refuse "${local_oid} does not descend from ${remote_ref} at ${remote_oid}" \
        "an update that is not a fast-forward is refused"
    fi
  fi
done

if [[ "${seen}" -eq 0 ]]; then
  refuse "git supplied no ref update that sends a commit, and a gate with nothing to check cannot pass"
fi

while IFS= read -r variable; do
  unset "${variable}"
done < <(git rev-parse --local-env-vars)
unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR

common=$(git -C "${repository}" rev-parse --path-format=absolute --git-common-dir)
key=$(printf '%s' "${repository}" | git hash-object --stdin | cut -c1-12)
scratch="${TMPDIR:-/tmp}"
checkout="${scratch%/}/jlreq-pre-push-${key}/tree"
build="${repository}/target/pre-push"

job=""
elapsed=0

stop_job() {
  local waited=0 cleanup_status=0
  if [[ -z "${job}" ]]; then
    return 0
  fi
  if kill -TERM -- "-${job}"; then
    :
  else
    cleanup_status=$?
    say "cleanup TERM returned status ${cleanup_status} for process group ${job}; checking before escalation"
  fi
  while kill -0 -- "-${job}" 2>/dev/null && ((waited < 10)); do
    sleep 1
    waited=$((waited + 1))
  done
  if kill -KILL -- "-${job}"; then
    :
  else
    cleanup_status=$?
    say "cleanup KILL returned status ${cleanup_status} for process group ${job}"
  fi
  if wait "${job}"; then
    :
  else
    cleanup_status=$?
    say "cleanup wait returned status ${cleanup_status} for checked process ${job}"
  fi
  job=""
}

trap stop_job EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM

require_exact_tree() {
  local now changes
  now=$(git -C "${checkout}" rev-parse --verify HEAD)
  if [[ "${now}" != "${head}" ]]; then
    refuse "HEAD of ${checkout} moved from ${head} to ${now} while the gate ran"
  fi
  changes=$(git -C "${checkout}" status --porcelain=v1 --untracked-files=all)
  if [[ -n "${changes}" ]]; then
    say "the gate changed the tree of ${head} in ${checkout}:"
    printf '%s\n' "${changes}" >&2
    exit 1
  fi
}

within_budget() {
  local started status=0
  started=$(date +%s)
  set -m
  "$@" </dev/null &
  job=$!
  set +m
  while kill -0 "${job}" 2>/dev/null; do
    elapsed=$(($(date +%s) - started))
    if ((elapsed >= budget_seconds)); then
      stop_job
      say "just ci passed its ${budget_seconds}s budget and was stopped at ${elapsed}s" \
        "inspect the visible failing phase before revising the finite budget"
      exit 124
    fi
    sleep 1
  done
  wait "${job}" || status=$?
  job=""
  elapsed=$(($(date +%s) - started))
  if ((status != 0)); then
    say "just ci failed after ${elapsed}s, so ${head} is not pushed"
    exit "${status}"
  fi
  if ((elapsed > expected_seconds)); then
    say "just ci passed in ${elapsed}s, over the ${expected_seconds}s planning expectation" \
      "record end-to-end timing before revising the expectation or budget"
  fi
}

mkdir -p "$(dirname "${checkout}")" "${build}"
if [[ -e "${checkout}/.git" && "$(git -C "${checkout}" rev-parse --path-format=absolute --git-common-dir 2>/dev/null)" == "${common}" ]]; then
  changes=$(git -C "${checkout}" status --porcelain=v1 --untracked-files=all)
  if [[ -n "${changes}" ]]; then
    say "cached verification tree is dirty in ${checkout}; preserve and inspect its changes before retrying:"
    printf '%s\n' "${changes}" >&2
    exit 1
  fi
  git -C "${checkout}" checkout --quiet --detach "${head}"
else
  rm -rf "${checkout}"
  git -C "${repository}" worktree prune
  git -C "${repository}" worktree add --quiet --detach "${checkout}" "${head}"
fi
if [[ -e "${checkout}/target" && ! -L "${checkout}/target" ]]; then
  rm -rf "${checkout}/target"
fi
ln -sfn "${build}" "${checkout}/target"
cd "${checkout}"
require_exact_tree

say "checking ${head} in ${checkout} once, within ${budget_seconds}s including compilation"
within_budget mise exec -- just ci
require_exact_tree
say "${head} passed just ci in ${elapsed}s"
