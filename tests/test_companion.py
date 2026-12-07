"""#97 L28,36: obsolete companion slots are ignored by Watchdog."""
import unittest
import test_owned_identity


class CompanionCompatibilityTests(unittest.TestCase):
    def test_historical_panel_slot_is_ignored(self):
        test_owned_identity.OwnedIdentityTests().test_old_binding_ignores_obsolete_panel()
