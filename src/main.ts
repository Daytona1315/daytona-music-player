import '@fontsource-variable/inter';
import '@fontsource-variable/manrope';
import '@fontsource-variable/rubik';
import '@fontsource-variable/lora';
import '@fontsource-variable/jetbrains-mono';
import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('Root mount element #app not found');
}

const app = mount(App, { target });

export default app;
