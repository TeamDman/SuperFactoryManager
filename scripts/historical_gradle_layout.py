"""Expected Gradle layout change for the plain historical release tree checks."""
from hashlib import sha256
import json
import subprocess
import tarfile

PREFIX = 'platform/minecraft/projections/'
ROLES = ('access-transformer', 'configurations', 'dependencies', 'java-toolchain', 'mixin',
         'plugins', 'process-resources', 'run-configurations')
DISPATCHERS = {f'gradle/versioned-{role}.gradle' for role in ROLES}
SHARED = ('archive-name', 'generate-grammar-source', 'idea-excludes', 'idea-module-downloads',
          'jar-jar', 'jar-manifest', 'java-compile-encoding', 'java-compiler', 'publishing',
          'source-excludes', 'source-sets', 'test')
EXCLUDES = ('gametest-java.txt', 'main-java.txt', 'test-java.txt')
FLAT_PATHS = ({'build.gradle', 'gradle/plugin-classpath.txt'}
              | {f'gradle/{name}.gradle' for name in (*ROLES, *SHARED)}
              | {f'gradle/source-excludes/{name}' for name in EXCLUDES})


# These pairs bind the old Git trees and the per-target flattened outputs, including
# wrapper guards and script order. The release families share the same Gradle inputs.
GRADLE_LAYOUT_PAIRS = {
    '1.19.2': '2fd8b3c77187129262ab18ee51d53e604f85262c55573d1eb400fd19c9f5db00',
    '1.19.4': '03037076ae2c131b664f40cca1c218ed1a112f460d11c3407372f71305b0619c',
    '1.20': 'b2216381066058184d83e372780bc03b92701e169341784c1452d78f7e3672a4',
    '1.20.1': '3c18fbbc6c8162c4462fb82a79b64aeac06a6f6c97ec8a52644d90259c17cb5d',
    '1.20.2': '735daa2075e7c7471b8ed79d1d55882d2998f55a7ab056f725098593fecca18d',
    '1.20.3': 'f8ccff519cc69e3e539c645f37e67e8d6afa02e8c93dcb3120cf213b696d08a5',
    '1.20.4': 'da3aa906ba6b9ffa340c0e612425b1d38aef6f7fe42787795992c12572f80058',
    '1.21.0': '75650eda0741ce5f5bc0236e95c1167d4550015a5a55921d1907303471009d5f',
    '1.21.1': '08890ae6d3db2eea2a57cda1018f937b00596f5f67397a379c91817581a2143f',
    '26.1.2': '6d21becfe050eca0696ffeed39db8c02a64b3a4f2639f8f2f68122c9bde86d98',
}


def digest(data):
    return sha256(data).hexdigest()


def identity(files):
    """Hash sorted project-relative path and byte-digest pairs, including membership."""
    return digest(json.dumps(files, sort_keys=True, separators=(',', ':')).encode())


def layout_path(path):
    parts = path.split('/')
    return (path in FLAT_PATHS
            or path in DISPATCHERS
            or (len(parts) >= 3 and parts[0] == 'gradle'
                and parts[1] in (*ROLES, 'source-excludes')))


def archived_project_hashes(root, revision, family):
    prefix = PREFIX + family + '/'
    files = {}
    with subprocess.Popen(['git', 'archive', revision, prefix], cwd=root,
                          stdout=subprocess.PIPE) as child:
        with tarfile.open(fileobj=child.stdout, mode='r|') as archive:
            for entry in archive:
                if entry.isdir():
                    continue
                assert entry.isfile() and entry.name.startswith(prefix), entry.name
                assert entry.size <= 16 * 1024 * 1024, entry.name
                files[entry.name.removeprefix(PREFIX)] = digest(archive.extractfile(entry).read())
        assert child.wait(timeout=30) == 0
    return files


def project_differences(target, historical, candidate):
    """Check exact paths/bytes, allowing just the reviewed 141-to-25 Gradle rewrite."""
    old_gradle = {p: h for p, h in historical.items() if layout_path(p)}
    new_gradle = {p: h for p, h in candidate.items() if layout_path(p)}
    changed = [path for path in historical.keys() | candidate.keys()
               if not layout_path(path) and historical.get(path) != candidate.get(path)]
    membership = new_gradle.keys() ^ FLAT_PATHS
    changed.extend(membership)
    before, after = identity(old_gradle), identity(new_gradle)
    if identity({'before': before, 'after': after}) != GRADLE_LAYOUT_PAIRS[target]:
        changed.append(f'gradle/ (unreviewed {target} layout, historical {before}, candidate {after})')
    return sorted(changed)
