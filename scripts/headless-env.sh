# Sourced by the scripts that start headless rundr processes (test.sh, look.sh, census.sh, perf.sh).
#
# A headless process has no compositor to say which GPU it is on, so Rune asks the Vulkan loader for every installed driver, on a thread. NVIDIA's, installed on a machine with no NVIDIA card, finds nothing and is
# unloaded again, and a process started (`fork`) at that moment by another thread runs the fork handler of the library that is going away: `rundr --scene change-git` died so once in a gate (SIGSEGV in
# `pthread_mutex_lock` under `libnvidia-glcore`, 23 Dec). A window is not touched by it: there Rune loads the compositor's own driver only. So a driver with no card is left out. Who has said something keeps their say.
if [ -z "${VK_LOADER_DRIVERS_DISABLE:-}${VK_DRIVER_FILES:-}${VK_ICD_FILENAMES:-}" ] && [ "$(uname)" = Linux ] && [ ! -e /proc/driver/nvidia ]; then
  export VK_LOADER_DRIVERS_DISABLE='*nvidia*'
fi
