#!/bin/bash
# VoiceOver made scriptable on CI's throwaway macOS runner (GitHub's hosted images), for
# crates/core/kompoz-platform/tests/macos_assistive.rs: refuses to run anywhere else.
#
# What it changes (the runner's own state, thrown away with it; nothing of the system's protection turned off):
# - VoiceOver's preferences: its AppleScript control on (SCREnableAppleScript), its welcome screen off;
# - VoiceOver's own switch for that control (/private/var/db/Accessibility/.VoiceOverAppleScriptEnabled, a file only
#   root writes, and only where System Integrity Protection is already off, as on GitHub's images);
# - the user's TCC.db: Apple events from the runner's processes to VoiceOver and System Events allowed (what a
#   person answers in the dialog the first script would show).
# What the image already grants is only printed: its system TCC.db's Accessibility entries (the runner's agent,
# bash, osascript), which the Accessibility API needs.
#
# The same as guidepup's setup (github.com/guidepup/setup) does for its VoiceOver automation on these runners.

set -u

if [ "${GITHUB_ACTIONS:-}" != true ] || [ "${RUNNER_ENVIRONMENT:-}" != github-hosted ] || [ "$(uname)" != Darwin ]; then
  echo "refused: this changes VoiceOver's and TCC's settings; it is for GitHub's hosted macOS runners only" >&2
  exit 1
fi

sw_vers
csrutil status || true
darwin=$(uname -r | cut -d. -f1)

echo "The system TCC.db's Accessibility entries (the image's):"
sudo -n sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" \
  "SELECT client, auth_value FROM access WHERE service = 'kTCCServiceAccessibility'" || true

defaults write com.apple.VoiceOver4/default SCREnableAppleScript -bool true
defaults write com.apple.VoiceOverTraining doNotShowSplashScreen -bool true

if csrutil status | grep -q disabled; then
  sudo -n sh -c 'printf a > /private/var/db/Accessibility/.VoiceOverAppleScriptEnabled' || true
fi
ls -la /private/var/db/Accessibility/ 2>&1 || true

# Apple events to VoiceOver and System Events, from the processes a step's commands run under.
user_db="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
now=$(date +%s)
columns="service,client,client_type,auth_value,auth_reason,auth_version,csreq,policy_id,indirect_object_identifier_type,indirect_object_identifier,indirect_object_code_identity,flags,last_modified"
extra=""
if [ "$darwin" -ge 23 ]; then
  columns="$columns,pid,pid_version,boot_uuid,last_reminded"
  extra=",NULL,NULL,'UNUSED',$now"
fi
rows=""
for client in /bin/bash /bin/zsh /usr/bin/osascript /usr/sbin/sshd \
  /usr/local/opt/runner/runprovisioner.sh /usr/local/opt/runner/provisioner/provisioner \
  /opt/hca/start_hca.sh /opt/hca/hosted-compute-agent; do
  for target in com.apple.VoiceOver com.apple.systemevents; do
    rows="$rows${rows:+,}('kTCCServiceAppleEvents','$client',1,2,3,1,NULL,NULL,0,'$target',NULL,NULL,$now$extra)"
  done
done
for i in 1 2 3 4 5; do
  if sudo -n sqlite3 -bail "$user_db" \
    "INSERT OR REPLACE INTO access ($columns) VALUES $rows;"; then
    echo "the user's TCC.db: Apple events to VoiceOver and System Events allowed"
    break
  fi
  sleep 2
done

# VoiceOver once on and off, so that its own preferences exist; the preference written again after.
/System/Library/CoreServices/VoiceOver.app/Contents/MacOS/VoiceOverStarter &
for i in $(seq 30); do pgrep -x VoiceOver > /dev/null && break; sleep 1; done
sleep 5
pkill -x VoiceOver || true
for i in $(seq 10); do pgrep -x VoiceOver > /dev/null || break; sleep 1; done
defaults write com.apple.VoiceOver4/default SCREnableAppleScript -bool true
exit 0
