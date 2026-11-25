"""Check the #621/#527 recipe migration in the tracked releases, without builds.

Run: python scripts/test_release_recipe_namespaces.py
Reproduce baseline: python scripts/test_release_recipe_namespaces.py --family sfm-4.34.0
The baseline invocation must fail; its tracked resources intentionally stay unchanged.
"""
import argparse
import json
from pathlib import Path
import re
import unittest

VERSIONS = ['1.19.2','1.19.4','1.20','1.20.1','1.20.2','1.20.3','1.20.4','1.21.0','1.21.1','26.1.2']
BASE_NAMES = ['disk_reset','label_gun_reset','tough_cable_horizontal','tough_cable_vertical',
              'tough_fancy_cable_horizontal','tunnelled_cable_horizontal','tunnelled_cable_vertical',
              'tunnelled_fancy_cable_horizontal','tunnelled_fancy_cable_vertical',
              'tunnelled_manager_horizontal','tunnelled_manager_vertical','uncraft_tunnelled_manager']
EXTRA_NAMES = ['fancy_to_cable','tough_to_cable','tough_fancy_to_fancy']

def expected_names(version):
    return BASE_NAMES + (EXTRA_NAMES if version == '26.1.2' else [])

def transform_advancement(obj, version):
    """Only recipe references change; vanilla parent/trigger/item IDs are retained."""
    result = json.loads(json.dumps(obj))
    mapping = {'minecraft:'+name:'sfm:'+name for name in expected_names(version)}
    for criterion in result.get('criteria',{}).values():
        conditions = criterion.get('conditions',{})
        if conditions.get('recipe') in mapping:
            conditions['recipe'] = mapping[conditions['recipe']]
    if 'recipes' in result.get('rewards',{}):
        result['rewards']['recipes'] = [mapping.get(id,id) for id in result['rewards']['recipes']]
    return result

def recipe_resource_paths(project):
    """Include every namespace and both Minecraft directory spellings."""
    paths = set()
    for kind in ('recipe', 'recipes', 'advancement', 'advancements'):
        for path in project.glob(f'src/*/resources/data/*/{kind}/**/*'):
            if path.is_file():
                paths.add(path.relative_to(project).as_posix())
    return paths


class RecipeNamespaceTests(unittest.TestCase):
    root = Path(__file__).resolve().parents[1]
    family = 'sfm-4.35.0'

    def project(self, version, family=None):
        return self.root/'platform/minecraft/projections'/(family or self.family)/('mc-'+version)

    def test_issue_621_no_stale_minecraft_owned_recipes(self):
        for version in VERSIONS:
            with self.subTest(version=version):
                project = self.project(version)
                directory = 'recipe' if version in ['1.21.0','1.21.1','26.1.2'] else 'recipes'
                base = project/'src/generated/resources/data'
                stale = list((base/'minecraft'/directory).glob('*.json'))
                self.assertEqual([],stale,'SFM-owned recipe IDs incorrectly use minecraft:')
                for name in expected_names(version):
                    recipe = json.loads((base/'sfm'/directory/(name+'.json')).read_text())
                    if name.endswith('_reset'):
                        self.assertEqual('sfm:'+name,recipe['type'])
                    else:
                        self.assertTrue(recipe['type'].startswith('minecraft:'))

    def test_issue_527_advancement_references(self):
        for version in VERSIONS:
            with self.subTest(version=version):
                directory = 'advancement' if version in ['1.21.0','1.21.1','26.1.2'] else 'advancements'
                category = 'sfm' if version == '1.19.2' else 'misc'
                data = self.project(version)/'src/generated/resources/data'
                for name in expected_names(version):
                    if name.endswith('_reset'):
                        continue
                    suffix = directory+'/recipes/'+category+'/'+name+'.json'
                    self.assertFalse((data/'minecraft'/suffix).exists(),suffix)
                    obj = json.loads((data/'sfm'/suffix).read_text())
                    self.assertEqual('minecraft:recipes/root',obj['parent'])
                    self.assertEqual(['sfm:'+name],obj['rewards']['recipes'])
                    criterion = obj['criteria']['has_the_recipe']
                    self.assertEqual('minecraft:recipe_unlocked',criterion['trigger'])
                    self.assertEqual('sfm:'+name,criterion['conditions']['recipe'])

    def test_release_selects_recipe_namespace_and_declares_its_version(self):
        catalog = json.loads((self.root/'platform/minecraft/projections.json').read_text())
        for version in VERSIONS:
            with self.subTest(version=version):
                old = catalog['sfm-4.34.0/mc-'+version]
                new = catalog['sfm-4.35.0/mc-'+version]
                self.assertEqual(old['minecraft_version'],new['minecraft_version'])
                self.assertEqual('release',new['environment'])
                self.assertEqual('4.34.0', old['mod_version'])
                self.assertEqual('4.35.0', new['mod_version'])
                self.assertNotIn('recipe_namespace', old['features'])
                self.assertIn('recipe_namespace', new['features'])
                for family, entry in [('sfm-4.34.0', old), ('sfm-4.35.0', new)]:
                    properties = (self.project(version, family)/'gradle.properties').read_text()
                    self.assertEqual([entry['mod_version']], re.findall(r'(?m)^mod_version=(.+)$', properties))

    def test_issue_621_datagen_changes_only_explicit_recipe_ids(self):
        relative='src/datagen/java/ca/teamdman/sfm/datagen/SFMRecipesDatagen.java'
        for version in VERSIONS:
            with self.subTest(version=version):
                old=(self.project(version,'sfm-4.34.0')/relative).read_text()
                expected=re.sub(r'\.save\(writer, "([a-z_]+)"\);',r'.save(writer, "sfm:\1");',old)
                pattern=r'(BuiltInRegistries\.RECIPE_SERIALIZER\.getKey\(SFMRecipeSerializers\.(DISK_RESET|LABEL_GUN_RESET)\.get\(\)\)\.getPath\(\)|SFMRecipeSerializers\.(DISK_RESET|LABEL_GUN_RESET)\.getPath\(\))'
                expected=re.sub(pattern,lambda m:'"sfm:'+('disk_reset' if 'DISK_RESET' in m[0] else 'label_gun_reset')+'"',expected)
                actual=(self.project(version,'sfm-4.35.0')/relative).read_text()
                self.assertEqual(expected,actual)
                test=(self.project(version,'sfm-4.35.0-extended')/'src/test/java/ca/teamdman/sfm/test/Issue621RecipeNamespaceTests.java').read_text()
                self.assertNotIn('{%',actual)
                self.assertNotIn('{%',test)

    def test_recipe_and_advancement_parity_except_reviewed_namespace_moves(self):
        for version in VERSIONS:
            with self.subTest(version=version):
                old = self.project(version, 'sfm-4.34.0')
                new = self.project(version, 'sfm-4.35.0')
                singular = version in ('1.21.0', '1.21.1', '26.1.2')
                recipes = 'recipe' if singular else 'recipes'
                advancements = 'advancement' if singular else 'advancements'
                category = 'sfm' if version == '1.19.2' else 'misc'
                data = 'src/generated/resources/data'
                names = expected_names(version)
                recipe_moves = {f'{recipes}/{name}.json' for name in names}
                advancement_moves = {f'{advancements}/recipes/{category}/{name}.json'
                                     for name in names if not name.endswith('_reset')}
                moves = {f'{data}/minecraft/{suffix}': f'{data}/sfm/{suffix}'
                         for suffix in recipe_moves | advancement_moves}

                baseline = recipe_resource_paths(old)
                self.assertEqual(set(), moves.keys() - baseline, 'reviewed moves absent from baseline')
                self.assertEqual(set(), set(moves.values()) & baseline, 'namespace move collides with baseline resource')
                self.assertEqual((baseline - moves.keys()) | set(moves.values()), recipe_resource_paths(new))
                for relative in sorted(baseline):
                    output = moves.get(relative, relative)
                    original = old/relative
                    actual = new/output
                    if relative in moves and relative.startswith(f'{data}/minecraft/{advancements}/'):
                        self.assertEqual(transform_advancement(json.loads(original.read_bytes()), version),
                                         json.loads(actual.read_bytes()), output)
                    else:
                        self.assertEqual(original.read_bytes(), actual.read_bytes(), output)

    def test_release_notes_explain_recipe_namespace_migration(self):
        relative = 'src/main/resources/assets/sfm/template_programs/changelog.sfml'
        for version in VERSIONS:
            with self.subTest(version=version):
                lines = (self.project(version)/relative).read_text(encoding='utf-8').splitlines()
                start = lines.index('---- 4.35.0 ----') + 1
                end = next((i for i in range(start, len(lines)) if lines[i].startswith('---- ')), len(lines))
                notes = lines[start:end]
                for entry in (
                    '-- Fix SFM recipe IDs and their advancement references using the minecraft namespace (#621, #527).',
                    '-- Named crafting and reset recipes now use sfm: IDs. Recipe ingredients and results are unchanged.',
                    '-- Datapacks and commands referencing the old minecraft: IDs must switch to sfm: (#527, #621).',
                    '-- Move recipe overrides to data/sfm; previously unlocked recipes with changed IDs may need unlocking again.',
                ):
                    self.assertIn(entry, notes)


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repo-root',type=Path,default=RecipeNamespaceTests.root)
    parser.add_argument('--family',default=RecipeNamespaceTests.family)
    args=parser.parse_args()
    RecipeNamespaceTests.root=args.repo_root.resolve()
    RecipeNamespaceTests.family=args.family
    suite=unittest.defaultTestLoader.loadTestsFromTestCase(RecipeNamespaceTests)
    # Baseline reproduction needs no new family on disk.
    if args.family != 'sfm-4.35.0':
        suite=unittest.TestSuite(t for t in suite if t._testMethodName in ['test_issue_621_no_stale_minecraft_owned_recipes','test_issue_527_advancement_references'])
    raise SystemExit(not unittest.TextTestRunner(verbosity=2).run(suite).wasSuccessful())
