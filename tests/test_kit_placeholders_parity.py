"""Spec #78 L43, L61, L69: reject Dispatch placeholders before launching anything."""
import re
import unittest
import test_parity
from test_parity import DISPATCH_SECTION, kit_open


class KitPlaceholderParityTests(unittest.TestCase):
    twin = test_parity.KitParityTests.twin

    def test_each_dispatch_placeholder_names_the_field_without_opening_an_executor(self):
        # Spec #78 L61: diagnose placeholders before validating their values.
        for label in ('Branch de integração', 'Modelo dos executores',
                      'Esforço dos executores', 'Permissões dos executores',
                      'Harness dos executores', 'Checkout de integração',
                      'Testes obrigatórios', 'Testes do executor', 'Testes da integração',
                      'Limites', 'Sempre porta única'):
            text = re.sub(r'^'+label+r':.*\n', '', DISPATCH_SECTION, flags=re.M)
            text += label+': `<esforço>`\n'
            seen = self.twin(test_parity.KitParityTests.steps(kit_open()), agents=text)
            self.assertEqual(seen['results'][0]['code'], 1)
            self.assertEqual(seen['results'][0]['stderr'],
                             'Watchdog kit: Dispatch field '+label+' still holds a placeholder\n')
            self.assertEqual(seen['herdr'], [])
            self.assertEqual(seen['worktrees'], [])
