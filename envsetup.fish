# AOSP Fish support
#
# A minimal, self-contained patch that adds first-class Fish support to AOSP’s build.
# Source this file in Fish instead of envsetup.sh.
#
# Usage (fish):
#   source build/envsetup.fish
#   lunch aosp_arm64-eng
#   m -j (nproc)

if not type -q bash
    echo "envsetup.fish: bash is required (not found in PATH)" 1>&2
    return 1
end

if not test -f build/envsetup.sh
    echo "envsetup.fish: Run from the AOSP root (build/envsetup.sh not found)" 1>&2
    return 1
end

# Import selected parts of the Bash environment into fish after running a command.
# It:
#   - sources build/envsetup.sh in bash
#   - runs the requested command (e.g., lunch <combo>)
#   - prints env as NUL-separated pairs
#   - imports PATH and selected vars into fish
function __aosp_import_env --description 'Import env from bash after running a command'
    set -l subcmd (string join " " -- (string escape -- $argv))
    set -l out (bash -lc "source build/envsetup.sh >/dev/null; $subcmd; env -0" | string split0)
    for kv in $out
        set -l name (string split -m1 '=' -- $kv)[1]
        set -l val  (string split -m1 '=' -- $kv)[2]
        switch $name
            case 'PATH'
                # Convert colon PATH to fish list
                set -l parts (string split ':' -- $val)
                set -gx PATH $parts
            case 'ANDROID*' 'OUT_DIR' 'TARGET_PRODUCT' 'TARGET_BUILD_VARIANT' 'TARGET_BUILD_TYPE' 'TARGET_RELEASE' 'TARGET_BUILD_APPS' 'TARGET_DEVICE' 'TARGET_ARCH' 'TARGET_2ND_ARCH' 'JAVA_HOME' 'GOMA_DIR' 'USE_CCACHE' 'CCACHE_DIR' 'LANG' 'LC_ALL'
                set -gx $name $val
        end
    end
end

# Show where we are
function croot --description 'cd to top of the tree'
    if set -q ANDROID_BUILD_TOP
        cd $ANDROID_BUILD_TOP
    else
        echo 'croot: ANDROID_BUILD_TOP not set. Run lunch first.' 1>&2
        return 1
    end
end

# Select a lunch combo (interactive with no args)
function lunch --description 'Select a lunch combo (fish wrapper)'
    if test (count $argv) -gt 0
        __aosp_import_env lunch (string join " " -- $argv)
    else
        __aosp_import_env lunch
    end
    if set -q TARGET_PRODUCT; and set -q TARGET_BUILD_VARIANT
        if set -q TARGET_RELEASE
            echo "Lunch: $TARGET_PRODUCT-$TARGET_RELEASE-$TARGET_BUILD_VARIANT"
        else
            echo "Lunch: $TARGET_PRODUCT-$TARGET_BUILD_VARIANT"
        end
    end
end

# Tapas wrapper (optional)
function tapas --description 'Select TAPAS apps (fish wrapper)'
    if test (count $argv) -eq 0
        echo 'Usage: tapas <app> [<app> ...]'
        return 1
    end
    __aosp_import_env tapas (string join " " -- $argv)
end

# Build wrappers. Always source envsetup.sh inside bash so helper funcs exist.
function m --description 'Build (fish wrapper)'
    set -l args (string escape -- $argv)
    bash -lc "source build/envsetup.sh >/dev/null; m $args"
end

function mm --description 'Build current module (fish wrapper)'
    set -l args (string escape -- $argv)
    bash -lc "source build/envsetup.sh >/dev/null; mm $args"
end

function mmm --description 'Build modules in dir (fish wrapper)'
    set -l args (string escape -- $argv)
    bash -lc "source build/envsetup.sh >/dev/null; mmm $args"
end

function mma --description 'Build all in current dir (fish wrapper)'
    set -l args (string escape -- $argv)
    bash -lc "source build/envsetup.sh >/dev/null; mma $args"
end

# Common greps/helpers proxied through bash so behavior matches AOSP
function jgrep;  bash -lc "source build/envsetup.sh >/dev/null; jgrep  (string escape -- $argv)"; end
function cgrep;  bash -lc "source build/envsetup.sh >/dev/null; cgrep  (string escape -- $argv)"; end
function mgrep;  bash -lc "source build/envsetup.sh >/dev/null; mgrep  (string escape -- $argv)"; end
function resgrep;bash -lc "source build/envsetup.sh >/dev/null; resgrep (string escape -- $argv)"; end
function sgrep;  bash -lc "source build/envsetup.sh >/dev/null; sgrep  (string escape -- $argv)"; end
function godir;  bash -lc "source build/envsetup.sh >/dev/null; godir  (string escape -- $argv)"; end

echo 'AOSP fish environment loaded. Run: lunch <combo>  then: m -j (nproc)'
