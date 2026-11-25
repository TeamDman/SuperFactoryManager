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
    '1.19.2': 'be184ea79cd9078b072c9f678a7272be75f7224c8c33ee948ea711c93f7d87d1',
    '1.19.4': 'a8e8ade2c83a0b30c86802b6164df9eb798ea619eb6c17350d6e07a8fdfff716',
    '1.20': '587c06c3c64b6a1ef68127a5346890e67268d5a64d07a4b692725bf0115c618f',
    '1.20.1': '8ec0a7376d61eeb06f6b91401dd2b0bc5592024b8726e9c0707c88d988833335',
    '1.20.2': 'bb81a63dfa474791210236ccb805e1478f1613d564664b8a73aa8259c18b72cd',
    '1.20.3': '184b4f4a117c4bde7037f81992e2feec3fd93eaef4e3855ab23a31330f9b8987',
    '1.20.4': 'a7235b58cbef6ea31ed984714bfd024896f34b691468cd9addc0183d8d70d98e',
    '1.21.0': '2b8b2091e19f714319bdcb088d38369be62ab500383ff0e6ee602e86db455c58',
    '1.21.1': 'f52d74325ff8a64758d7f735ecd56137695283d0683b8d57d1604d22f59e7342',
    '26.1.2': 'b1710cf6de379eb0d99f6c63be33d33224b53a4e5bec29e52ab4d55f896eb141',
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
