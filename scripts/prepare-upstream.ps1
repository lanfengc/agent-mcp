[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('agent-browser', 'agent-desktop')]
    [string]$Project,

    [Parameter(Mandatory)]
    [string]$Upstream,

    [Parameter(Mandatory)]
    [string]$Target
)

$ErrorActionPreference = 'Stop'
$python = Get-Command python.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1
$root = Split-Path -Parent $PSScriptRoot
$upstreamRoot = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Upstream)
$tempRoot = [IO.Path]::GetTempPath()

$prepare = @'
import io
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile


GIT_ENV = {**os.environ, "GIT_OPTIONAL_LOCKS": "0", "GIT_NO_LAZY_FETCH": "1",
           "GIT_TERMINAL_PROMPT": "0", "GIT_ALLOW_PROTOCOL": ""}
for name in tuple(GIT_ENV):
    if name in {"GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE",
                "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                "GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT", "GIT_NAMESPACE",
                "GIT_PREFIX"}:
        del GIT_ENV[name]
GIT_ENV["GIT_NO_REPLACE_OBJECTS"] = "1"

REGULAR_MODES = {"100644", "100755"}
WINDOWS_DEVICE = re.compile(r"(?i)(?:CON|CONIN\$|CONOUT\$|PRN|AUX|NUL|COM[1-9\u00b9\u00b2\u00b3]|LPT[1-9\u00b9\u00b2\u00b3])")
FORBIDDEN = re.compile(r'[\x00-\x1f<>:"\\|?*]')


class PrepareError(Exception):
    pass


def git(root, *args, statuses=(0,), input=None):
    result = subprocess.run(
        ["git", "--no-optional-locks", "-c", "core.fsmonitor=false", "-C", str(root), *args],
        input=input, capture_output=True, env=GIT_ENV,
    )
    if result.returncode not in statuses:
        error = result.stderr.decode("utf-8", errors="replace").strip()
        raise PrepareError(f"git {args[0]} failed ({result.returncode}): {error}")
    return result


def snapshot(root, project):
    notices = (root / "THIRD_PARTY_NOTICES.md").read_text(encoding="utf-8-sig")
    section = re.search(rf"(?m)^## {re.escape(project)}[ \t]*\n(.*?)(?=^## |\Z)",
                        notices, flags=re.DOTALL)
    lines = re.findall(r"(?m)^- Snapshot: (.+)$", section[1] if section else "")
    if len(lines) == 1:
        match = re.search(r"\x60([0-9a-f]{40})\x60", lines[0])
        if match and len(re.findall(r"\x60[0-9a-f]{40}\x60", lines[0])) == 1:
            return match[1]
    raise PrepareError(f"expected one fixed Snapshot SHA in the {project} notices section")


def checked_path(raw):
    path = raw.decode("utf-8")
    for part in path.split("/"):
        folded = part.casefold()
        if (not part or part.endswith((".", " ")) or FORBIDDEN.search(part)
                or WINDOWS_DEVICE.fullmatch(part.split(".")[0].rstrip(" "))
                or folded in {".git", "git~1"}):
            raise PrepareError(f"unsafe Windows source path: {path!r}")
    return path


def nul_records(data):
    return data.split(b"\0")[:-1]


def tree(upstream, commit):
    entries = {}
    for record in nul_records(git(upstream, "ls-tree", "-r", "-z", commit).stdout):
        metadata, path = record.split(b"\t", 1)
        mode, _, oid = metadata.decode("ascii").split()
        entries[checked_path(path)] = (mode, oid)
    return entries


def local_index(root, project):
    entries = {}
    prefix = (project + "/").encode("ascii")
    for record in nul_records(git(root, "ls-files", "-z", "--stage", "--", project).stdout):
        metadata, path = record.split(b"\t", 1)
        if not path.startswith(prefix):
            raise PrepareError(f"{project} must be a directory in the main worktree")
        mode, _, stage = metadata.decode("ascii").split()
        if stage != "0":
            raise PrepareError(f"resolve unmerged local index entry first: {os.fsdecode(path)!r}")
        entries[checked_path(path[len(prefix):])] = mode
    for path in nul_records(git(root, "ls-files", "-z", "--others", "--exclude-standard",
                                "--", project).stdout):
        if not path.startswith(prefix):
            raise PrepareError(f"{project} must be a directory in the main worktree")
        entries.setdefault(checked_path(path[len(prefix):]), "100644")
    return entries


def parent_paths(path):
    parts = path.split("/")
    return ("/".join(parts[:i]) for i in range(1, len(parts)))


def check_case(*inventories):
    spellings = {}
    for inventory in inventories:
        for path in inventory:
            for part in (*parent_paths(path), path):
                first = spellings.setdefault(part.casefold(), part)
                if first != part:
                    raise PrepareError(f"Windows case collision: {first!r}, {part!r}")


def lookup(root, relative):
    path = root
    parts = relative.split("/")
    for index, part in enumerate(parts):
        path = path / part
        try:
            info = path.lstat()
        except (FileNotFoundError, NotADirectoryError):
            return None, None
        if (stat.S_ISLNK(info.st_mode)
                or (getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)):
            return None, "local symbolic link or reparse point"
        if index < len(parts) - 1:
            if not stat.S_ISDIR(info.st_mode):
                return None, "local file blocks the parent directory"
        elif not stat.S_ISREG(info.st_mode):
            return None, "local path is not a regular file"
    return path, None


def canonical(data):
    if b"\0" in data:
        return data, False
    try:
        data.decode("utf-8")
    except UnicodeDecodeError:
        return data, False
    return data.replace(b"\r\n", b"\n"), True


def equivalent(a, b):
    if a is None or b is None:
        return a is b
    return a[0] == b[0] and canonical(a[1])[0] == canonical(b[1])[0]


def read_changes(upstream, paths, bases, targets):
    # Amortize Windows process startup across files, with bounded batch sizes.
    for start in range(0, len(paths), 32):
        chunk = paths[start:start + 32]
        entries = [(bases.get(path), targets.get(path)) for path in chunk]
        ids = sorted({e[1] for pair in entries for e in pair if e and e[0] in REGULAR_MODES})
        blobs = {}
        if ids:
            request = "".join(oid + "\n" for oid in ids).encode("ascii")
            response = io.BytesIO(git(upstream, "cat-file", "--batch", input=request).stdout)
            for oid in ids:
                key, kind, size = response.readline().decode("ascii").split()
                if key != oid or kind != "blob":
                    raise PrepareError(f"unexpected Git object for {oid}")
                blobs[oid] = response.read(int(size))
                if len(blobs[oid]) != int(size) or response.read(1) != b"\n":
                    raise PrepareError(f"truncated Git object {oid}")
        for path, pair in zip(chunk, entries):
            sides = [(e[0], blobs[e[1]]) if e and e[0] in REGULAR_MODES else None for e in pair]
            yield path, pair, sides


def stage(out, scope, relative, data):
    path = out.joinpath(scope, *relative.split("/"))
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return path.relative_to(out).as_posix()


def merge_text(out, base, local, target):
    local_text, base_text, upstream_text = (canonical(value[1]) for value in (local, base, target))
    if not all(text[1] for text in (local_text, base_text, upstream_text)):
        return None, "both sides changed binary content"
    with tempfile.TemporaryDirectory(dir=out) as temp:
        root = Path(temp)
        for name, (data, _) in zip(("local", "base", "upstream"),
                                    (local_text, base_text, upstream_text)):
            (root / name).write_bytes(data)
        result = git(root, "merge-file", "--stdout", "--diff3",
                     "-L", "local", "-L", "baseline", "-L", "upstream",
                     "local", "base", "upstream", statuses=range(128))
    data = result.stdout
    if local[1].count(b"\r\n") == local[1].count(b"\n") > 0:
        data = data.replace(b"\n", b"\r\n")
    return data, "overlapping text changes" if result.returncode else None


def record_conflict(out, record, reason, base, local, target, merged=None):
    copies = {
        name: stage(out, f"conflicts/{name}", record["path"], side[1])
        for name, side in (("baseline", base), ("local", local), ("upstream", target))
        if side is not None
    }
    if merged is not None:
        copies["merged"] = stage(out, "conflicts/merged", record["path"], merged)
    return {**record, "reason": reason, "copies": copies}


def reconcile(out, path, entries, sides, local_path, local_mode, blocked):
    base_entry, target_entry = entries
    base, target = sides
    local = (local_mode, local_path.read_bytes()) if local_path else None
    record = {
        "path": path,
        "baselineMode": base_entry[0] if base_entry else None,
        "localMode": local_mode if local else None,
        "upstreamMode": target_entry[0] if target_entry else None,
    }
    if (base_entry and base is None) or (target_entry and target is None):
        blocked = "upstream entry is not a regular file"
    if blocked:
        return "conflicts", record_conflict(out, record, blocked, base, local, target)
    if equivalent(local, target):
        return None, None
    if equivalent(local, base):
        if target is None:
            return "deleted", record
        mode, data = target
    elif base is None or local is None or target is None:
        reason = "both sides added the file" if base is None else "deletion overlaps an edit"
        return "conflicts", record_conflict(out, record, reason, base, local, target)
    else:
        mode = target[0] if local[0] == base[0] else local[0]
        if canonical(local[1])[0] == canonical(base[1])[0]:
            data = target[1]
        elif canonical(target[1])[0] == canonical(base[1])[0]:
            data = local[1]
        else:
            data, conflict = merge_text(out, base, local, target)
            if conflict:
                return "conflicts", record_conflict(out, record, conflict, base, local, target, data)
    return ("modified" if local else "added"), {
        **record, "mode": mode, "file": stage(out, "changes", path, data),
    }


def prepare(root, project, upstream, tag, temp):
    if not re.fullmatch(r"v?(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", tag):
        raise PrepareError("Target must be a stable version tag such as v1.2.3")
    for candidate in (root, upstream):
        top = Path(os.fsdecode(git(candidate, "rev-parse", "--show-toplevel").stdout.rstrip(b"\r\n")))
        if top.resolve() != candidate:
            raise PrepareError(f"expected a Git worktree root: {candidate}")
    local_root = root / project
    if not local_root.is_dir() or local_root.resolve() != local_root:
        raise PrepareError(f"expected a real project directory: {local_root}")
    baseline = snapshot(root, project)
    target = git(upstream, "rev-parse", "--verify", f"refs/tags/{tag}^{{commit}}").stdout.decode("ascii").strip()
    if git(upstream, "merge-base", "--is-ancestor", baseline, target, statuses=(0, 1)).returncode:
        raise PrepareError("Target does not descend from the recorded upstream Snapshot")
    bases = tree(upstream, baseline)
    targets = tree(upstream, target)
    indexed = local_index(root, project)
    check_case(bases, targets, indexed)
    paths, excluded = [], []
    local_dirs = {parent for path in indexed for parent in parent_paths(path)}
    rules = json.loads((root / "customizations/windows-only.json").read_text(encoding="utf-8-sig"))[project]
    omitted = tuple(p for p in rules if p.endswith("/")
                    and p[:-1] not in local_dirs and not (local_root / p).exists())
    platform_files = {p for p in rules if not p.endswith("/")}
    for path in sorted(bases.keys() | targets.keys()):
        if bases.get(path) == targets.get(path):
            continue
        if ((path.startswith(omitted) or path in platform_files)
                and path not in indexed and not (local_root / path).exists()):
            excluded.append({"path": path, "baseline": bases.get(path), "target": targets.get(path)})
        else:
            paths.append(path)
    inspected = {path: lookup(local_root, path) for path in paths}
    ignore_candidates = [path for path in paths if path not in indexed and not inspected[path][1]]
    ignored = set()
    if ignore_candidates:
        names = b"".join(f"{project}/{path}".encode("utf-8") + b"\0" for path in ignore_candidates)
        result = git(root, "check-ignore", "--stdin", "-z", statuses=(0, 1), input=names)
        ignored = {value.decode("utf-8").split("/", 1)[1] for value in nul_records(result.stdout)}
    base_dirs = {parent for path in bases for parent in parent_paths(path)}
    if any(temp == source or source in temp.parents for source in (root, upstream)):
        raise PrepareError("the temporary directory must be outside both worktrees")
    out = Path(tempfile.mkdtemp(prefix="agent-mcp-upstream-", dir=temp))
    manifest = {"project": project, "source": str(upstream), "baseline": baseline,
                "targetTag": tag, "targetCommit": target, "added": [], "modified": [],
                "deleted": [], "conflicts": [], "excludedPlatforms": excluded}
    try:
        for path, entries, sides in read_changes(upstream, paths, bases, targets):
            base, _ = entries
            local_path, blocked = inspected[path]
            mode = indexed.get(path)
            if mode not in REGULAR_MODES and mode is not None:
                local_path, blocked = None, "local entry is not a regular file"
            if mode is None:
                if path in ignored or local_path:
                    blocked = "local path is ignored or outside the source inventory"
                local_path = None
            if base is None and local_path is None and not blocked and "/" in path:
                parent = path.rsplit("/", 1)[0]
                if parent not in local_dirs or not (local_root / parent).is_dir():
                    blocked = ("new file under a directory missing from the local source"
                               if parent in base_dirs else "new directory requires review")
            group, record = reconcile(out, path, entries, sides, local_path, mode, blocked)
            if group:
                manifest[group].append(record)
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    except BaseException:
        shutil.rmtree(out)
        raise
    return out


try:
    root, project, upstream, tag, temp = sys.argv[1:]
    print(prepare(Path(root).resolve(strict=True), project, Path(upstream).resolve(strict=True),
                  tag, Path(temp).resolve(strict=True)))
except (PrepareError, OSError, UnicodeError, ValueError) as exc:
    sys.exit(f"prepare-upstream: {exc}")
'@

$prepare | & $python.Source -I -B -X utf8 - $root $Project $upstreamRoot $Target $tempRoot
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
