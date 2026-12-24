// SPDX-FileCopyrightText: Cadasto B.V.
// SPDX-License-Identifier: BUSL-1.1

import {
  arrow,
  box,
  code,
  day,
  does,
  doors,
  drawing,
  facts,
  figures,
  heading,
  label,
  main,
  note,
  opening,
  rule,
  say,
  section,
  stack,
  stands,
  text,
} from '@ferrohealth/site';

import { release } from '../release.js';

const GH = 'https://github.com/FerroHEALTH/FerroFED';
const lead =
  'FerroFED is a gateway between the record servers of different organisations. An application asks it as if it were one server.';

const part = (medicine, from) => main(medicine, 'small') + label(`from the ${from}`);
const picture = drawing(
  'ferrofed',
  'A doctor asks which medicines a patient uses. FerroFED asks a hospital, a general practice and a nursing home at once, and gives one answer that says where each part came from. It keeps no copy.',
  [
    box(label('One question') + main('Which medicines does this patient use?')),
    arrow,
    stack(['Hospital', 'General practice', 'Nursing home'].map((place) => box(main(place, 'small'), { own: true }))),
    arrow,
    box(
      label('One answer') +
        part('Enoxaparin', 'hospital') +
        part('Metformin', 'general practice') +
        part('Paracetamol', 'nursing home') +
        rule +
        label('FerroFED keeps no copy'),
      { share: 2 },
    ),
  ],
);

// The badges CI writes into this repository, with the label in plain words; its version stays the badge's.
const requirements = '/docs/evaluate/myhealth-eu.html';
const tests = [
  ['myhealth-eu-badge', /^MyHealth@EU catalogue v(.+)$/, 'MyHealth@EU requirements $1, self-assessed', `${GH}/blob/main/conformance/myhealth-eu.tsv`],
  ['myhealth-eu/search', /^NCP API .+ search$/, 'Searches of a national contact point answered', requirements],
  ['myhealth-eu/core', /^Core (.+)$/, 'MyHealth@EU core profiles $1', requirements],
  ['myhealth-eu/laboratory', /^Laboratory (.+)$/, 'MyHealth@EU laboratory report $1', requirements],
  ['myhealth-eu/discharge', /^HDR (.+)$/, 'MyHealth@EU discharge report $1', requirements],
  ['myhealth-eu/imaging', /^Imaging (.+)$/, 'MyHealth@EU imaging report $1', requirements],
];
const measured = async (badge) =>
  figures(
    await Promise.all(
      tests.map(async ([name, form, words, record]) => {
        const { label: said, message } = await badge(name);
        if (!form.test(said)) throw new Error(`the badge ${name} is called ${said}, which this page has no words for`);
        return [said.replace(form, words), message, record];
      }),
    ),
  );

const covers = (safe, uses) =>
  facts([
    [
      'One query',
      'An ordinary AQL query, with nothing special in it. Order, pages, <code>DISTINCT</code> and totals hold over all servers. What cannot be exact is refused, with the reason.',
      [['What a client sends and gets', '/docs/integrate/client-contract.html']],
    ],
    [
      'Identity',
      'The patient is found first, over IHE PIXm, PDQm or XCPD. A query that would leak a number is refused, and every outgoing request is checked again.',
      [['Where the number stops', '/docs/how-it-works/identifier-hygiene.html']],
    ],
    [
      'Missing answers',
      'Each server is reported with its state. If one does not answer in time, the query fails, unless you ask for the marked part with every missing server named.',
      [['Partial answers', '/docs/integrate/client-contract.html']],
    ],
    [
      'Changes',
      'A new version goes only to the server that made the first one. A stored query is kept at the gateway, never changed, and given to the members.',
      [
        ['Follow-ups and writes', '/docs/how-it-works/follow-ups-and-writes.html'],
        ['stored queries', '/docs/integrate/stored-queries.html'],
      ],
    ],
    [
      'European documents',
      'Patient summaries, prescriptions, dispensations, laboratory, imaging and discharge reports in the HL7 Europe profiles, from an openEHR record or a member’s own FHIR server.',
      [
        ['Patient summary', '/docs/integrate/patient-summary.html'],
        ['contact point', '/docs/integrate/national-contact-point.html'],
      ],
    ],
    [
      'Access',
      'OAuth 2.0 and DPoP for who asks, and a separate credential for each server. Consent can be checked first.',
      [
        ['Authentication', '/docs/operate/authentication.html'],
        ['consent', '/docs/operate/consent.html'],
      ],
    ],
    [
      'Access log',
      'Every access, with who asked and the kinds of data.',
      [['Access log', '/docs/operate/access-log.html']],
    ],
    [
      'Console',
      'Runs queries and stored queries, adds and changes members, and shows consent decisions, the audit trail, certificates, open incidents and which servers answer.',
      [['Console', '/docs/operate/operator-console.html']],
    ],
    [
      'Encryption',
      `Counted as safe against quantum computers: ${safe} of the ${uses} uses that a standard covers. The list says how each use is counted.`,
      [['Every use', `${GH}/blob/main/docs/post-quantum.md`]],
    ],
  ]);

const command = `curl -fsSLO \\
${GH}/releases/latest/download/compose.yaml
docker compose up --wait`;

const ways = facts([
  [
    'Docker Compose',
    'The command above, with four FerroEHR servers, FerroPIX and made-up patients. You then send one query to all four.',
    [['Quickstart', '/docs/operate/container.html#the-quickstart']],
  ],
  [
    'Images',
    '<code>ghcr.io/ferrohealth/ferrofed</code> and <code>ferrofed-console</code>, for amd64 and arm64, each with signed proof of where it was built (SLSA Build Level 3) and a list of its components (SBOM).',
    [['The image', '/docs/operate/container.html#the-image']],
  ],
  [
    'Kubernetes',
    'A kustomize package with every release: the gateway, its network rules and its disruption budget, each image fixed by its digest.',
    [['Kubernetes', '/docs/operate/kubernetes.html']],
  ],
  ['Program', '<code>ferrofed</code> for Linux, x86_64 and aarch64.', [['Releases', `${GH}/releases/latest`]]],
  [
    'It needs',
    'The openEHR servers you already run, and a patient index. Tested with FerroEHR. EHRbase is checked for the node profile alone.',
    [['A production deployment', '/docs/operate/production.html']],
  ],
]);

const documentation = doors([
  {
    title: 'Evaluate',
    about: 'Does it fit?',
    links: [
      ['How it works', '/docs/how-it-works/overview.html'],
      ['What FerroFED claims', '/docs/evaluate/what-ferrofed-claims.html'],
      ['Regulatory status', '/docs/evaluate/regulatory-status.html'],
      ['Licensing', '/docs/evaluate/licensing.html'],
    ],
  },
  {
    title: 'Integrate',
    about: 'How do I call it?',
    links: [
      ['The client contract', '/docs/integrate/client-contract.html'],
      ['Patient summary', '/docs/integrate/patient-summary.html'],
      ['Errors', '/docs/integrate/errors.html'],
      ['Federation Tier specification', 'https://syntaric.github.io/openehr-federation-spec/'],
    ],
  },
  {
    title: 'Operate',
    about: 'What does running it take?',
    links: [
      ['Production', '/docs/operate/production.html'],
      ['Configuration', '/docs/operate/configuration.html'],
      ['Hardening', '/docs/operate/hardening.html'],
    ],
  },
  {
    title: 'Contribute',
    about: 'How is the work organised?',
    links: [
      ['How we work', '/docs/contribute/how-the-work-is-organised.html'],
      ['Checks', '/docs/contribute/checks-and-gates.html'],
      ['Changelog', '/docs/changelog.html'],
    ],
  },
  {
    title: 'Project',
    links: [
      ['Releases', `${GH}/releases`],
      ['Roadmap', `${GH}/milestones`],
      ['Issues', `${GH}/issues`],
      ['Security policy', `${GH}/security/policy`],
    ],
  },
]);

/** @type {import('@ferrohealth/site').PageModule['default']} */
export default async ({ record }) => {
  const badge = (name) => record(`../../conformance/${name}.json`);
  const [, safe, uses] = (await badge('post-quantum-badge')).message.match(/^(\d+)\/(\d+)$/) ?? [];
  if (!uses) throw new Error('the post-quantum badge is no count of uses');
  const { version, published } = await release();
  return {
    title: 'FerroFED: the rest of the record, wherever it is kept',
    description: lead,
    data: {
      '@context': 'https://schema.org',
      '@type': 'SoftwareSourceCode',
      name: 'FerroFED',
      description: lead,
      codeRepository: GH,
      programmingLanguage: 'Rust',
      license: `${GH}/blob/main/LICENSE`,
      applicationCategory: 'HealthApplication',
      runtimePlatform: 'Linux',
    },
    main: [
      opening({
        title: 'The rest of the record, wherever it is kept',
        lead,
        actions: [
          ['Run it', '#run'],
          ['Read the documentation', '/docs/'],
        ],
        picture,
      }),
      section({
        title: 'What it does',
        id: 'does',
        body: does([
          ['Says what is missing', 'When an organisation does not answer, the application is told.'],
          [
            'Keeps identity apart',
            'Each server is asked by its own record number. The patient’s other numbers stay out of the question.',
          ],
          ['Checks who asks', 'It can check consent first, and it records every access.'],
          ['Sends changes home', 'A change goes to the server that holds the record.'],
          [
            'Connects to Europe',
            'It gives summaries, prescriptions and reports to a national contact point, in the draft European format.',
          ],
        ]),
      }),
      section({
        title: 'Measured',
        id: 'measured',
        body:
          text(
            'FerroFED against the requirements and profiles of MyHealth@EU, the network between national contact points.',
          ) +
          (await measured(badge)) +
          note(
            `Self-tested and self-assessed. <a href="https://ferrohealth.eu/ehds/">What is missing, and why</a> · <a href="${requirements}">requirement by requirement</a> · <a href="/docs/evaluate/conformance-statement.html">the test behind each point of the federation standard</a>.`,
          ),
      }),
      section({ title: 'What it covers', id: 'covers', body: covers(safe, uses) }),
      section({
        title: 'Standards it speaks',
        id: 'standards',
        body: text(
          'openEHR Federation Tier with AQL 1.0.1 and REST API 1.1.0, HL7 FHIR R4, and IHE PIXm, PDQm and XCPD.',
        ),
      }),
      section({
        title: 'Run it',
        id: 'run',
        body:
          text('With Docker, on your own machine:') +
          code(command) +
          note(
            'Between the two, make one signing key. The <a href="/docs/operate/container.html">quickstart</a> starts a patient index and four record servers with it, with made-up patients.',
          ) +
          heading('Other ways') +
          ways,
      }),
      section({
        title: 'In the family',
        id: 'family',
        body:
          text(
            'FerroFED asks <a href="https://ferropix.eu/">FerroPIX</a> who the patient is and <a href="https://ferroterm.eu/">FerroTERM</a> what a code means. It reads <a href="https://ferroehr.eu/">FerroEHR</a> and other openEHR servers, and writes the European format with the library of <a href="https://ferrobridge.eu/">FerroBRIDGE</a>.',
          ) + text('<a href="https://ferrohealth.eu/">All seven products on ferrohealth.eu</a>'),
      }),
      section({ title: 'Documentation', id: 'documentation', body: documentation }),
      section({
        title: 'Where it stands',
        id: 'status',
        deep: true,
        body:
          say(`Release ${version}, <span class="whole">${day(published)}</span>.`) +
          stands([
            'FerroFED is not certified and has no CE marking. The test results we publish are our own.',
            'Free to test, and free for non-commercial use. A hospital that runs it for its patients, or a company in its business, needs a <a href="https://ferrohealth.eu/licence/">commercial licence</a>.',
          ]),
      }),
    ].join('\n'),
  };
};
