'use strict';
const $ = (id) => document.getElementById(id);
const subtitles = ['Enter your email to get started.', 'Create and confirm your password.', 'Choose your Minecraft username.', 'Your account is ready.'];
const problems = {
  username_taken: 'That username is already registered.',
  email_in_use: 'That email already has an account.',
  bad_email: 'Please enter a valid email address.',
  weak_password: 'Password must contain at least 8 characters.',
  firebase_not_configured: 'Sign-up is not set up on the server yet.',
  database_unavailable: 'The server cannot save right now. Try again soon.',
};

function showStep(n) {
  document.querySelectorAll('.step').forEach((el, i) => el.classList.toggle('active', i === n - 1));
  document.querySelectorAll('.progress span').forEach((el, i) => el.classList.toggle('active', i < n));
  $('error').classList.remove('show');
  $('subtitle').textContent = subtitles[n - 1];
}
function error(message) {
  $('error').textContent = message;
  $('error').classList.add('show');
}

document.addEventListener('click', (event) => {
  const go = event.target.dataset?.go;
  if (go === 'email') {
    if (!$('email').value.trim() || !$('email').checkValidity()) error(problems.bad_email);
    else showStep(2);
  } else if (go === 'password') {
    if ($('password').value.length < 8) error(problems.weak_password);
    else if ($('password').value !== $('confirm').value) error('Passwords do not match.');
    else showStep(3);
  } else if (go === 'done') location.reload();
  else if (go) showStep(Number(go));
});

// Enter moves forward instead of submitting an unfinished form
$('signup').addEventListener('keydown', (event) => {
  if (event.key !== 'Enter' || $('step3').classList.contains('active')) return;
  event.preventDefault();
  document.querySelector('.step.active [data-go]').click();
});

$('signup').addEventListener('submit', async (event) => {
  event.preventDefault();
  const username = $('username').value.trim();
  if (!/^[A-Za-z0-9_]{3,16}$/.test(username)) return error('Username must be 3-16 letters, numbers or underscores.');
  const button = event.submitter;
  button.disabled = true;
  try {
    const response = await fetch('/api/account/register', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ username, email: $('email').value.trim(), password: $('password').value }),
    });
    const reply = await response.json();
    if (!response.ok) return error(problems[reply.error] || 'Could not create the account.');
    $('password').value = $('confirm').value = '';
    $('result').textContent = `Username: ${username}`;
    showStep(4);
  } catch {
    error('Could not reach the server.');
  } finally {
    button.disabled = false;
  }
});
