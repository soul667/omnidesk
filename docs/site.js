(() => {
  const $ = selector => document.querySelector(selector);
  const all = selector => [...document.querySelectorAll(selector)];
  const lang = $('#language');
  const menu = $('#menu-button');
  const demo = $('#demo');
  const theater = $('#theater');
  const manager = $('#manager');
  const search = $('#manager input');
  const overview = $('#overview-button');
  const desktop = $('#desktop-button');
  const zoom = $('#zoom');
  const screens = all('.previews button').map((button, index) => ({
    button,
    position: ['center', 'left', 'right'][index],
    name: button.textContent.trim(),
    wallpaper: button.querySelector('img').getAttribute('src')
  }));

  // Keep the Chinese copy in the HTML so links and instructions work without JS.
  const englishFromUrl = () => new URLSearchParams(location.search).get('lang') === 'en';
  let english = englishFromUrl();
  const t = (zh, en) => english ? en : zh;
  const copy = all('[data-en], [data-en-label]').map(node => {
    const attr = node.hasAttribute('data-en-label') ? 'aria-label' : node.matches('meta') ? 'content' : null;
    const zh = attr ? node.getAttribute(attr) : node.textContent;
    return () => {
      const value = t(zh, node.dataset.enLabel || node.dataset.en);
      if (attr) node.setAttribute(attr, value);
      else node.textContent = value;
    };
  });

  function translate() {
    document.documentElement.lang = t('zh-CN', 'en');
    lang.lang = t('en', 'zh-CN');
    lang.querySelector('span').textContent = t('English', '中文');
    copy.forEach(update => update());
    for (const track of $('#walkthrough video').textTracks) {
      track.mode = track.language === t('zh', 'en') ? 'showing' : 'disabled';
    }
    search.placeholder = t('搜索窗口', search.dataset.enPlaceholder);
    if (theater.open) zoom.setAttribute('aria-label', t('退出放大', 'Exit expanded view'));
    // Search matches both languages. Keep buttons, scroll and the dialog's
    // original opener intact when Back/Forward changes the language.
    for (const card of all('#sample-windows .app')) setWindowContent(card, apps[card.dataset.app]);
    for (const row of all('#results button')) setResultContent(row, apps[row.dataset.app]);
    updateStatus();
  }

  lang.onclick = () => {
    english = !english;
    const url = new URL(location.href);
    url.searchParams.set('lang', t('zh', 'en'));
    history.replaceState(null, '', url);
    translate();
  };
  window.addEventListener('popstate', () => {
    const next = englishFromUrl();
    if (english === next) return;
    english = next;
    translate();
    // History restores the old viewport after popstate, possibly hiding focus.
    requestAnimationFrame(() => {
      const focused = document.activeElement;
      if (focused.matches('#results button, button.app')) {
        focused.scrollIntoView({ block: 'nearest', behavior: 'instant' });
      }
    });
  });

  function toggleMenu(open) {
    menu.setAttribute('aria-expanded', open);
    menu.querySelector('use').setAttribute('href', open ? '#close' : '#menu');
  }
  menu.onclick = () => {
    const open = menu.getAttribute('aria-expanded') !== 'true';
    toggleMenu(open);
    if (open) $('#navigation a').focus({ preventScroll: true });
  };
  $('#navigation').onclick = () => toggleMenu(false);
  document.addEventListener('keydown', event => {
    if (event.key === 'Escape' && menu.getAttribute('aria-expanded') === 'true') {
      toggleMenu(false);
      menu.focus();
    }
  });

  // Self-contained illustration: no host connection, session data or device APIs.
  const apps = [
    { screen: 0, title: ['旅行照片', 'Travel photos'], name: ['照片', 'Photos'], image: 'lake' },
    { screen: 0, title: ['行程安排', 'Itinerary'], name: ['日历', 'Calendar'], body: ['周六 · 山间徒步\n周日 · 湖边日出', 'Saturday · Alpine hike\nSunday · Sunrise at the lake'] },
    { screen: 1, title: ['gallery.css', 'gallery.css'], name: ['编辑器', 'Editor'], code: '.gallery {\n  display: grid;\n  gap: 16px;\n}' },
    { screen: 1, title: ['相册项目', 'Gallery project'], name: ['终端', 'Terminal'], code: '$ ls gallery/\nindex.html\ngallery.css\nphotos/' },
    { screen: 2, title: ['拍摄清单', 'Shot list'], name: ['笔记', 'Notes'], body: ['✓  山顶的云海\n✓  湖边的小屋\n○  午夜的星空', '✓  Clouds over the peaks\n✓  Lakeside cabin\n○  Stars at midnight'] },
    { screen: 2, title: ['星空', 'Night sky'], name: ['图像查看器', 'Image viewer'], image: 'night' }
  ];
  let current = 0;
  let showingOverview = false;
  const front = screens.map((_, i) => apps.find(app => app.screen === i));
  const showingDesktop = [true, false, false];

  function element(tag, text = '') {
    const node = document.createElement(tag);
    node.textContent = text;
    return node;
  }

  function sampleWindow(app) {
    const card = element(showingOverview ? 'button' : 'div');
    card.className = 'app' + (app.code ? ' dark' : app.body ? ' note' : '');
    card.dataset.app = apps.indexOf(app);
    setWindowContent(card, app);
    if (showingOverview) card.onclick = () => focusApp(app);
    return card;
  }

  function setWindowContent(card, app) {
    const content = element('div');
    content.className = 'app-content';
    if (app.image) {
      const image = element('img');
      image.src = `./${app.image}.webp`;
      image.alt = '';
      content.append(image);
    } else if (app.code) {
      content.append(element('pre', app.code));
    } else {
      for (const line of t(...app.body).split('\n')) content.append(element('span', line));
    }
    card.replaceChildren(element('strong', t(...app.title)), content);
  }

  function updateStatus() {
    const label = showingOverview ? t('概览', 'Overview') : showingDesktop[current] ? t('桌面', 'Desktop') : t(...front[current].title);
    $('#demo-status').textContent = `${screens[current].name} · ${label}`;
  }

  function render() {
    const screen = screens[current];
    const bare = !showingOverview && showingDesktop[current];
    const wallpaper = $('#wallpaper');
    if (wallpaper.getAttribute('src') !== screen.wallpaper) wallpaper.src = screen.wallpaper;
    screens.forEach(item => { item.button.dataset.position = item.position; });
    all('[data-monitor]').forEach(button => button.setAttribute('aria-pressed', Number(button.dataset.monitor) === current));
    overview.setAttribute('aria-pressed', showingOverview);
    desktop.setAttribute('aria-pressed', bare);
    $('.workspace').classList.toggle('overview', showingOverview);
    const visible = showingOverview ? apps.filter(app => app.screen === current) : bare ? [] : [front[current]];
    $('#sample-windows').replaceChildren(...visible.map(sampleWindow));
    updateStatus();
  }

  function switchTo(index) {
    screens[current].position = screens[index].position;
    screens[index].position = 'center';
    current = index;
    showingOverview = false;
    render();
  }
  function focusApp(app) {
    front[app.screen] = app;
    showingDesktop[app.screen] = false;
    switchTo(app.screen);
    $('.hud [aria-pressed=true]').focus();
    if (!theater.open) demo.scrollIntoView({ block: 'nearest' });
  }
  all('[data-monitor]').forEach(button => {
    button.onclick = () => switchTo(Number(button.dataset.monitor));
  });
  overview.onclick = () => {
    showingOverview = !showingOverview;
    render();
  };
  desktop.onclick = () => {
    showingDesktop[current] = showingOverview || !showingDesktop[current];
    switchTo(current);
  };

  function setResultContent(row, app) {
    const title = element('span', t(...app.title));
    title.append(element('small', t(...app.name)));
    row.replaceChildren(title, element('b', t('聚焦', 'Focus')));
  }

  function filterWindows() {
    const query = search.value.trim().toLowerCase();
    const results = $('#results');
    results.replaceChildren();
    screens.forEach((screen, index) => {
      const matches = apps.filter(app => app.screen === index &&
        [...app.title, ...app.name].some(text => text.toLowerCase().includes(query)));
      if (!matches.length) return;
      const group = element('section');
      group.append(element('h3', screen.name));
      for (const app of matches) {
        const row = element('button');
        row.dataset.app = apps.indexOf(app);
        setResultContent(row, app);
        row.onclick = () => {
          manager.close();
          focusApp(app);
        };
        group.append(row);
      }
      results.append(group);
    });
    $('#empty').hidden = results.childElementCount > 0;
    $('.manager-list').scrollTop = 0;
  }

  function openManager() {
    search.value = '';
    // Leave the keyboard closed on touch devices until someone taps Search.
    search.autofocus = !matchMedia('(pointer: coarse)').matches;
    manager.showModal();
    filterWindows();
  }
  $('#manager-button').onclick = openManager;
  $('#try-search').onclick = openManager;
  const redact = $('#redact');
  redact.onclick = () => {
    redact.setAttribute('aria-checked', redact.getAttribute('aria-checked') !== 'true');
  };
  search.oninput = filterWindows;
  demo.addEventListener('keydown', event => {
    if (event.altKey && event.code === 'KeyW') {
      event.preventDefault();
      openManager();
    }
  });
  zoom.onclick = () => {
    if (theater.open) return theater.close();
    theater.append(demo);
    zoom.setAttribute('aria-label', t('退出放大', 'Exit expanded view'));
    zoom.querySelector('use').setAttribute('href', '#close');
    theater.showModal();
  };
  theater.onclose = () => {
    $('#stage').append(demo);
    zoom.setAttribute('aria-label', t('放大交互示意', 'Expand illustration'));
    zoom.querySelector('use').setAttribute('href', '#expand');
    zoom.focus({ preventScroll: true });
  };
  for (const dialog of [manager, theater]) {
    dialog.onclick = event => {
      if (event.target !== dialog) return;
      const rect = dialog.getBoundingClientRect();
      if (event.clientX < rect.left || event.clientX > rect.right || event.clientY < rect.top || event.clientY > rect.bottom) dialog.close();
    };
  }
  translate();
  render();
  all('.tools [hidden], #demo [hidden], #try-search, #redact').forEach(node => { node.hidden = false; });
})();
