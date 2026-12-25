import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from generate import Catalogue, shipped_ids


class Ids(unittest.TestCase):
    def setUp(self):
        self.cat = Catalogue(None)
        self.cat.shipped = {("sage", 5): "sage.stormwatch", ("sage", 6): "sage.stormwatch", ("sage", -5): "sage.cast"}
        self.cat.taken = {"sage.stormwatch", "sage.cast"}

    def test_a_new_effect_never_takes_a_shipped_id(self):
        self.assertEqual(self.cat.unique_id("sage", "stormwatch", [9]), "sage.stormwatch_2")
        self.assertEqual(self.cat.unique_id("sage", "stormwatch", [5]), "sage.stormwatch")

    def test_an_id_follows_its_effect_through_a_rename(self):
        self.assertEqual(self.cat.unique_id("sage", "renamed", [7, 6]), "sage.stormwatch")
        self.assertEqual(self.cat.unique_id("sage", "renamed", [-5]), "sage.cast")

    def test_an_id_is_given_out_once(self):
        ids = [self.cat.unique_id("sage", "stormwatch", [i]) for i in (5, 6, 7)]
        self.assertEqual(ids, ["sage.stormwatch", "sage.stormwatch_2", "sage.stormwatch_3"])

    def test_the_shipped_files_are_read(self):
        self.assertGreater(len(shipped_ids()), 1000)


if __name__ == "__main__":
    unittest.main()
