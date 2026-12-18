// k6 load test for the public read endpoints: GET /bounties (list) and GET /bounties/{id} (detail). #410
//
//   k6 run -e BASE_URL=http://localhost:3001 scripts/loadtest/public-read.js
//
// Seed the database with scripts/loadtest/seed.sql first. Start the API with TRUST_PROXY=1: every
// request sends a random X-Forwarded-For, otherwise the per-address limit (300 requests per minute)
// answers 429 within a second. Setup and target latency: docs/DEPLOYMENT.md, "Load testing".
//
// Knobs: RATE (requests per second, default 200), DURATION (default 60s), MAX_ID (highest seeded id).
import http from 'k6/http';
import { check } from 'k6';

const BASE = __ENV.BASE_URL || 'http://localhost:3001';
const RATE = Number(__ENV.RATE || 200);
const MAX_ID = Number(__ENV.MAX_ID || 10000);

export const options = {
  scenarios: {
    public_read: {
      executor: 'constant-arrival-rate',
      rate: RATE,
      timeUnit: '1s',
      duration: __ENV.DURATION || '60s',
      preAllocatedVUs: 50,
      maxVUs: 400,
    },
  },
  // The documented target. k6 exits non-zero if it is missed.
  thresholds: {
    'http_req_failed': ['rate<0.01'],
    'http_req_duration{endpoint:list}': ['p(95)<200'],
    'http_req_duration{endpoint:detail}': ['p(95)<100'],
    'dropped_iterations': ['count<1'],
  },
};

const pick = (a) => a[Math.floor(Math.random() * a.length)];
const LISTS = [
  '/bounties',
  '/bounties?sort=highest',
  '/bounties?sort=ending',
  '/bounties?status=RELEASED',
  '/bounties?q=parser',
  '/bounties?minAmount=1000000000&limit=50',
];

function headers(endpoint) {
  const ip = `10.${(Math.random() * 255) | 0}.${(Math.random() * 255) | 0}.${(Math.random() * 255) | 0}`;
  return { headers: { 'X-Forwarded-For': ip }, tags: { endpoint } };
}

// 60% list, 40% detail: roughly what the web app does (browse, then open a bounty and poll it).
export default function () {
  if (Math.random() < 0.6) {
    const res = http.get(BASE + pick(LISTS), headers('list'));
    check(res, { 'list 200': (r) => r.status === 200 });
  } else {
    const id = 1 + Math.floor(Math.random() * MAX_ID);
    const res = http.get(`${BASE}/bounties/${id}`, headers('detail'));
    check(res, { 'detail 200': (r) => r.status === 200 });
  }
}
