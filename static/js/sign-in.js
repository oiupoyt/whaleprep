// Google's button opens a window and hands back a signed token, which the form sends to our server.
// The home page compares the map with what this tab last showed, which may have been another student's.
try { sessionStorage.removeItem('wp-sea'); } catch { /* nothing kept */ }

const button = document.getElementById('google-button');
const form = document.getElementById('google-form');

const google = document.createElement('script');
google.src = 'https://accounts.google.com/gsi/client';
google.onload = () => {
  const { id } = window.google.accounts;
  id.initialize({
    client_id: button.dataset.clientId,
    ux_mode: 'popup',
    callback: ({ credential }) => {
      form.elements.credential.value = credential;
      form.submit();
    },
  });
  id.renderButton(button, { theme: 'outline', size: 'large', text: 'signin_with', shape: 'rectangular' });
};
document.head.append(google);
