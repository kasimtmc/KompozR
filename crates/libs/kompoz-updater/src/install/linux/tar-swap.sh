# kompoz-updater: a tar install's swap (updater.md section 6.3), run as `sh -c '<this>' sh <staged> <prefix> <pkg>`:
# by the user where the prefix is theirs, through pkexec where it isn't. This text is the library's own; the paths
# are only ever its positional arguments, never spliced into it.
#
#   <staged>  the new version unpacked and checked (bin/, lib/<pkg>/ with kompoz-installed-files.txt, share/ ...)
#   <prefix>  the install's prefix (~/.local, /usr/local ...)
#   <pkg>     the Cargo package (lib/<pkg>/)
#
# The new version is copied into lib/.<pkg>-update, lib/<pkg> is moved to lib/.<pkg>-old and the new one moved in;
# then every other path of the new list is written over the old one, each by a rename (atomic), what it replaces
# kept aside; the old list's paths that the new one lacks are removed last. Any failure before that puts back
# what was there. lib/.<pkg>-old (the running version's files) is removed at the next start, or by the next update.
set -u
umask 022
staged=$1
prefix=$2
pkg=$3
list=kompoz-installed-files.txt
lib=$prefix/lib
current=$lib/$pkg
update=$lib/.$pkg-update
old=$lib/.$pkg-old
backup=$old/.kompoz-replaced
journal=$old/.kompoz-written
swapped=0
had_current=0

# Whether $1 is a path the lists may hold: relative, no `.` or `..` part, not the package's own folder (swapped
# as a whole).
listed() {
    case $1 in
        '' | /* | . | .. | ./* | ../* | */. | */.. | */./* | */../* | *//*) return 1 ;;
        "lib/$pkg" | "lib/$pkg"/*) return 1 ;;
    esac
    return 0
}

there() {
    [ -e "$1" ] || [ -L "$1" ]
}

rollback() {
    if [ "$swapped" = 1 ]; then
        if [ -f "$journal" ]; then
            while IFS= read -r p || [ -n "$p" ]; do
                if there "$backup/$p"; then
                    mv -f -- "$backup/$p" "$prefix/$p"
                else
                    rm -f -- "$prefix/$p"
                fi
            done <"$journal"
        fi
        rm -rf -- "$current" "$backup" "$journal"
        if [ "$had_current" = 1 ]; then
            mv -- "$old" "$current"
        else
            rm -rf -- "$old"
        fi
    fi
    rm -rf -- "$update"
}

fail() {
    printf 'kompoz-updater: %s\n' "$*" >&2
    rollback
    exit 1
}

[ -d "$staged/lib/$pkg" ] && [ -f "$staged/lib/$pkg/$list" ] || fail "$staged: not $pkg's layout"
[ -d "$prefix" ] || fail "$prefix: no folder"
rm -rf -- "$update" "$old" || fail "an earlier update's folders can't be removed"
mkdir -p -- "$lib" || fail "$lib can't be made"
cp -R -P -- "$staged" "$update" || fail "the new version can't be copied into $update"

# The package's folder swapped.
if there "$current"; then
    mv -- "$current" "$old" || fail "$current can't be moved aside"
    had_current=1
else
    mkdir -- "$old" || fail "$old can't be made"
fi
swapped=1
mv -- "$update/lib/$pkg" "$current" || fail "the new version can't be moved into $current"
mkdir -p -- "$backup" || fail "$backup can't be made"
: >"$journal" || fail "$journal can't be written"

# The rest of the layout, each path by a rename over the old one.
while IFS= read -r p || [ -n "$p" ]; do
    listed "$p" || continue
    src=$update/$p
    dest=$prefix/$p
    dir=${dest%/*}
    there "$src" || fail "$p: not in the new version"
    if [ -d "$dest" ] && [ ! -L "$dest" ]; then
        fail "$dest: a folder where the new version has a file"
    fi
    mkdir -p -- "$dir" || fail "$dir can't be made"
    if there "$dest"; then
        case $p in
            */*) mkdir -p -- "$backup/${p%/*}" || fail "$backup can't be filled" ;;
        esac
        ln -P -- "$dest" "$backup/$p" 2>/dev/null || cp -P -- "$dest" "$backup/$p" || fail "$dest can't be kept aside"
    fi
    printf '%s\n' "$p" >>"$journal" || fail "$journal can't be written"
    tmp=$dir/.kompoz-new-${p##*/}
    rm -f -- "$tmp"
    cp -P -- "$src" "$tmp" || {
        rm -f -- "$tmp"
        fail "$tmp can't be written"
    }
    # (`mv` onto a link to a folder would move into it)
    if [ -L "$dest" ] && [ -d "$dest" ]; then
        rm -f -- "$dest"
    fi
    mv -f -- "$tmp" "$dest" || {
        rm -f -- "$tmp"
        fail "$dest can't be replaced"
    }
done <"$current/$list"

# Done: what the old version had and the new one hasn't removed (with the folders that leaves empty, below the
# prefix's own), the new version's copy and the kept files dropped.
if [ -f "$old/$list" ]; then
    while IFS= read -r p || [ -n "$p" ]; do
        listed "$p" || continue
        grep -qxF -- "$p" "$current/$list" && continue
        dest=$prefix/$p
        if [ -L "$dest" ] || [ -f "$dest" ]; then
            rm -f -- "$dest"
            d=${p%/*}
            while [ "$d" != "$p" ]; do
                case $d in
                    */*) ;;
                    *) break ;;
                esac
                rmdir -- "$prefix/$d" 2>/dev/null || break
                p=$d
                d=${d%/*}
            done
        fi
    done <"$old/$list"
fi
rm -rf -- "$update" "$backup" "$journal"
exit 0
