import { before, after, beforeEach, test } from 'node:test';
import { readFileSync } from 'node:fs';
import { initializeTestEnvironment, assertSucceeds, assertFails } from '@firebase/rules-unit-testing';
import { doc, setDoc, updateDoc, deleteField } from 'firebase/firestore';
let env;
const email = uid => `${uid}@example.invalid`;
const db = uid => env.authenticatedContext(uid, { email: email(uid) }).firestore();
const listing = { nsfw: false, artist_email: email('artist'), created_by: email('artist'), is_open: true };
before(async () => { env = await initializeTestEnvironment({ projectId: 'demo-sugerly-rules', firestore: { rules: readFileSync('firestore.rules', 'utf8') } }); });
after(async () => { await env?.cleanup(); });
beforeEach(async () => {
  await env.clearFirestore();
  await env.withSecurityRulesDisabled(async context => {
    const seed = context.firestore();
    for (const uid of ['artist', 'buyer', 'admin']) await setDoc(doc(seed, 'User', uid), { email: email(uid), role: uid === 'admin' ? 'admin' : 'user' });
    await setDoc(doc(seed, 'Commission', 'existing'), listing);
    await setDoc(doc(seed, 'CommissionOrder', 'paid'), { artist_email: email('artist'), buyer_email: email('buyer'), status: 'paid' });
  });
});
test('ordinary artists can open, close and reopen shops without a review', async () => {
  const ref = doc(db('artist'), 'Commission', 'new');
  await assertSucceeds(setDoc(ref, listing));
  await assertSucceeds(updateDoc(ref, { is_open: false }));
  await assertSucceeds(updateDoc(ref, { is_open: true, nsfw: true, covered_content: { title: 'Private preview' } }));
  await assertFails(updateDoc(ref, { artist_email: email('buyer') }));
  await assertFails(updateDoc(ref, { orders_completed: 7 }));
  await assertFails(updateDoc(doc(db('buyer'), 'Commission', 'new'), { title: 'stolen' }));
  await assertFails(setDoc(doc(db('buyer'), 'Commission', 'fake'), listing));
});

test('orders require a real, matching artist and an open listing', async () => {
  const request = { commission_id: 'existing', artist_email: email('artist'), artist_uid: 'artist', buyer_email: email('buyer'), status: 'requested', price: 10 };
  const order = doc(db('buyer'), 'CommissionOrder', 'new');
  await assertFails(setDoc(order, { ...request, artist_uid: 'buyer' }));
  await assertFails(setDoc(order, { ...request, paid_at: 'today' }));
  await assertSucceeds(setDoc(order, request));
  await assertSucceeds(updateDoc(doc(db('artist'), 'Commission', 'existing'), { is_open: false }));
  await assertFails(setDoc(doc(db('buyer'), 'CommissionOrder', 'closed'), request));
  await assertSucceeds(updateDoc(doc(db('artist'), 'CommissionOrder', 'paid'), { status: 'in_progress' }));
});

for (const kind of ['Commission', 'Artwork', 'CommunityPost', 'Reel']) {
  test(kind + ' accepts older clients, enforces covered previews and respects mutes', async () => {
    const data = { created_by: email('artist'), user_email: email('artist'), artist_email: email('artist') };
    const artist = db('artist');
    const ref = doc(artist, kind, 'new');
    const legacy = doc(artist, kind, 'old');
    await assertSucceeds(setDoc(legacy, data));
    await assertSucceeds(updateDoc(legacy, { title: 'Updated' }));
    await assertFails(setDoc(ref, { ...data, nsfw: 'yes' }));
    await assertFails(setDoc(ref, { ...data, nsfw: true }));
    const covered = { ...data, nsfw: true, title: 'Sensitive content', image_url: '', samples: [], covered_content: { title: 'Study', image_url: 'example.png' } };
    await assertFails(setDoc(ref, { ...covered, image_url: 'example.png' }));
    await assertFails(setDoc(ref, { ...covered, nsfw: false }));
    await assertSucceeds(setDoc(ref, covered));
    await assertFails(updateDoc(ref, { title: 'Uncovered' }));
    await assertFails(updateDoc(ref, { media_urls: ['leak'] }));
    await assertFails(updateDoc(ref, { samples: ['leak'] }));
    await assertFails(updateDoc(ref, { nsfw: deleteField(), covered_content: null }));
    await assertFails(updateDoc(ref, { nsfw: null }));
    await assertSucceeds(updateDoc(ref, { nsfw: false, covered_content: null, title: 'General' }));
    await assertSucceeds(setDoc(doc(artist, kind, 'safe'), { ...data, nsfw: false }));
    await updateDoc(doc(db('admin'), 'User', 'artist'), { muted_until_ms: Date.now() + 60000 });
    await assertFails(setDoc(doc(artist, kind, 'muted'), { ...data, nsfw: false }));
    await assertFails(setDoc(doc(artist, kind, 'mutedOld'), data));
  });
}

test('only managing admins can assign, rename and clear a role tag', async () => {
  const profile = doc(db('admin'), 'User', 'artist');
  const self = doc(db('artist'), 'User', 'artist');
  await assertFails(setDoc(doc(db('new'), 'User', 'new'), { email: email('new'), role: 'user', role_tag: 'Star' }));
  await assertFails(updateDoc(self, { role_tag: 'Admin' }));
  await assertFails(updateDoc(profile, { role_tag: 'x'.repeat(25) }));
  await assertFails(updateDoc(profile, { role_tag: 'two\nlines' }));
  await assertSucceeds(updateDoc(profile, { role_tag: 'Featured artist' }));
  await assertSucceeds(updateDoc(self, { bio: 'hi' }));
  await assertFails(updateDoc(self, { role_tag: '' }));
  await assertFails(updateDoc(doc(db('artist'), 'User', 'buyer'), { role_tag: 'Star' }));
  await assertSucceeds(updateDoc(profile, { role_tag: 'Star' }));
  await assertSucceeds(updateDoc(profile, { role_tag: '' }));
});
