"""Headless action-service checks. Requires existing JDK 17+, never downloads or listens.

Run after generating the extended matrix with the native source-project CLI.
These are policy/source checks, not Minecraft compilation or runtime acceptance.
"""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
CATALOG = json.loads((ROOT / 'platform/minecraft/projections.json').read_text())
FEATURES = json.loads((ROOT / 'platform/minecraft/feature-definitions.json').read_text())
TARGETS = sorted({'1.21.0' if entry['minecraft_version'] == '1.21' else entry['minecraft_version']
                  for entry in CATALOG.values()})
BASE = 'e2ba833b2b235835d69475b641e24b22bfd9551a'
LOCAL_ISOLATION_WITNESS = 'ba81a01fd93147b6595c90a841af2aebc71eb789'
HISTORICAL_IDE_PATHS = ('codestyles/Default.xml', 'intellij-java-code-style.xml')
HISTORICAL_IDE_BLOB = 'eea1d9e650e1b6847b5b9b6eae48b78d6c3141fc'
# Native builds and GameTests leave ignored state beside the authored project.
RUNTIME_PROJECT_DIRS = frozenset({'build', 'run', 'runGameTest', 'runGameTestPreview',
                                  'logs', '.gradle'})


class ActionServicesTests(unittest.TestCase):
    def test_real_policy_and_scheduler(self):
        java_home = Path(os.environ['JAVA_HOME'])
        java = java_home / 'bin' / ('java.exe' if os.name == 'nt' else 'java')
        javac = java_home / 'bin' / ('javac.exe' if os.name == 'nt' else 'javac')
        self.assertTrue(javac.is_file(), 'An existing JDK is required; do not install one automatically')
        names = ['SFMActionServiceSettings', 'SFMActionArbiter', 'SFMClientThreadGate', 'SFMActionWorkTracker']
        project = ROOT / 'platform/minecraft/projections/sfm-4.35.0-extended/mc-1.19.2'
        sources = [project / f'src/main/java/ca/teamdman/sfm/client/control/{n}.java' for n in names]
        sources.append(ROOT / 'scripts/action-services/SFMActionServicesContractTest.java')
        with tempfile.TemporaryDirectory(prefix='sfm-action-policy-') as output:
            subprocess.run([str(javac), '-d', output, *map(str, sources)], check=True)
            subprocess.run([str(java), '-cp', output, 'ca.teamdman.sfm.client.control.SFMActionServicesContractTest'], check=True)

    def test_all_target_extended_contract(self):
        for target in TARGETS:
            for release in ['4.34.0', '4.35.0']:
                key = f'sfm-{release}-extended/mc-{target}'
                with self.subTest(projection=key):
                    config = CATALOG[key]
                    self.assertEqual('dev', config['environment'])
                    self.assertTrue({'client_action_services', 'extended_release_regressions',
                                     'issue_610_portable_fixture'} <= set(config['features']))
                    for feature in config['features']:
                        self.assertIn(target, FEATURES[feature]['supported_targets'])
                        self.assertTrue(set(FEATURES[feature]['requires']) <= set(config['features']), feature)
                    project = ROOT / 'platform/minecraft/projections' / key
                    control = project / 'src/main/java/ca/teamdman/sfm/client/control'
                    for name in ['SFMClientActionRuntime', 'SFMClientControlLifecycle', 'SFMClientControlServer', 'SFMClientControlFileBridge', 'SFMClientCaptureService']:
                        source = (control / (name + '.java')).read_text()
                        self.assertNotIn('{%', source, name)
                    self.assertTrue((project / 'src/gametest/java/ca/teamdman/sfm/gametest/tests/regression/ReleaseEnergyExtractionProgressGameTest.java').is_file())
                    self.assertTrue((project / 'src/gametest/java/ca/teamdman/sfm/gametest/tests/regression/Issue610PortableControlsGameTest.java').is_file())

    def test_legacy_feature_dependencies(self):
        for name in ['client_control_cli', 'client_control_file_actions']:
            self.assertIn('client_action_services', FEATURES[name]['requires'])
        self.assertEqual(set(TARGETS), set(FEATURES['structured_action_results']['supported_targets']))

    def projected_witness(self, prefix):
        tree = subprocess.check_output(['git', 'ls-tree', '-r', '--full-tree', BASE, '--', prefix],
                                       cwd=ROOT, text=True)
        files = {}
        for line in tree.splitlines():
            metadata, path = line.split('\t', 1)
            files[path] = metadata.split()[2]
        for target in TARGETS:
            for relative in HISTORICAL_IDE_PATHS:
                path = f'{prefix}mc-{target}/{relative}'
                self.assertEqual(files.pop(path), HISTORICAL_IDE_BLOB, path)
        return {path: blob for path, blob in files.items()
                if '/src/generated/resources/.cache/' not in path}

    def stored_release_paths(self, prefix):
        paths = set()
        for target in TARGETS:
            project = ROOT / prefix / ('mc-' + target)
            cache = project / 'src/generated/resources/.cache'
            for folder, dirs, files in os.walk(project):
                directory = Path(folder)
                if directory == project:
                    dirs[:] = [d for d in dirs if d not in RUNTIME_PROJECT_DIRS]
                if directory == cache:
                    dirs.clear()
                    continue
                paths.update((directory / name).relative_to(ROOT).as_posix()
                             for name in files if name != '.sfm-core-project.json')
        return paths

    def test_plain_historical_tree(self):
        prefix = 'platform/minecraft/projections/sfm-4.34.0/'
        expected = self.projected_witness(prefix)
        for path in expected:
            self.assertTrue((ROOT / path).is_file(), path)
        hashes = subprocess.check_output(['git', 'hash-object', '--no-filters', '--stdin-paths'],
                                         input=''.join(str(ROOT / path) + '\n' for path in expected),
                                         cwd=ROOT, text=True).splitlines()
        self.assertEqual(len(expected), len(hashes))
        for (path, blob), actual in zip(expected.items(), hashes):
            self.assertEqual(blob, actual, 'Historical release byte drift: ' + path)
        self.assertEqual(set(expected), self.stored_release_paths(prefix), 'Historical file membership drift')


    def test_fixed_release_changes_only_fixture_membership(self):
        prefix = 'platform/minecraft/projections/sfm-4.35.0/'
        # Reviewed literal allowlist; feature metadata cannot enlarge this exception.
        moved_names = ['src/test/java/ca/teamdman/sfm/client/Issue493LabelGunChatTests.java', 'src/test/java/ca/teamdman/sfm/test/Issue583BufferLootTests.java', 'src/test/java/ca/teamdman/sfm/test/Issue621RecipeNamespaceTests.java', 'src/gametest/java/ca/teamdman/sfm/gametest/tests/regression/ReleaseEnergyExtractionProgressGameTest.java', 'src/gametest/java/ca/teamdman/sfm/gametest/tests/cable/tunnelled/TunnelledCapabilityForwardingGameTestGenerator.java', 'src/gametest/java/ca/teamdman/sfm/gametest/tests/cable/tunnelled/TunnelledCapabilityCacheRecoveryGameTestGenerator.java', 'src/gametest/java/ca/teamdman/sfm/gametest/tests/cable/tunnelled/TunnelledCapabilityRelayCycleGameTest.java', 'src/gametest/java/ca/teamdman/sfm/gametest/puppet/action/ManagedSessionPuppetAction.java', 'src/gametest/java/ca/teamdman/sfm/gametest/puppet/definition/ManagedSuperflatSessionGamePuppet.java']
        fixtures = {prefix + "mc-" + target + "/" + name
                    for target in TARGETS for name in moved_names}
        expected = {}
        for path, blob in self.projected_witness(prefix).items():
            if path in fixtures:
                self.assertFalse((ROOT / path).exists(), 'Regression fixture remains in plain release: ' + path)
            else:
                # Local historical-isolation review restored this helper from
                # the 4.34 witness before the action-service integration.
                # The cloud base predates that correction.
                expected[path] = (subprocess.check_output(
                    ['git', 'rev-parse', f'{LOCAL_ISOLATION_WITNESS}:{path}'], cwd=ROOT, text=True
                ).strip() if path.endswith('/src/test/java/ca/teamdman/sfml/test/SFMLTests.java')
                                  else blob)
                self.assertTrue((ROOT / path).is_file(), path)
        hashes = subprocess.check_output(['git', 'hash-object', '--no-filters', '--stdin-paths'],
                                         input=''.join(str(ROOT / path) + '\n' for path in expected),
                                         cwd=ROOT, text=True).splitlines()
        self.assertEqual(len(expected), len(hashes))
        for (path, blob), actual in zip(expected.items(), hashes):
            self.assertEqual(blob, actual, 'Unrelated fixed-release change: ' + path)
        self.assertEqual(set(expected), self.stored_release_paths(prefix))


if __name__ == '__main__':
    unittest.main()
