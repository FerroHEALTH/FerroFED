// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

/** @type {import('@ferrohealth/site').Site} */
export default {
  brand: 'ferrofed',
  name: 'FerroFED',
  url: 'https://ferrofed.eu',
  mark: '/assets/brand/ferrofed-icon.svg',
  favicon: '/assets/brand/favicon.svg',
  nav: [
    ['Documentation', '/docs/'],
    ['GitHub', 'https://github.com/FerroHEALTH/FerroFED'],
    ['Part of FerroHEALTH', 'https://ferrohealth.eu/'],
  ],
  footer: {
    links: [
      ['info@cadasto.com', 'mailto:info@cadasto.com'],
      ['Security', 'https://ferrohealth.eu/security/'],
      ['Licence', 'https://ferrohealth.eu/licence/'],
      ['Complaints and incidents', '/docs/evaluate/post-market.html'],
    ],
    small:
      'HL7® and FHIR® are registered trademarks of Health Level Seven International, and openEHR® of the openEHR Foundation. Neither endorses FerroFED.',
  },
};
