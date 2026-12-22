type Circuit = {id:string; track:string; track_id:string; layout:string; car:string; revision:string};
type Lap = {id:string; circuit_id:string; pilot:string; track:string; layout:string; car:string; lap_ms:number; published_ms:number};
type Pilot = {id:string; name:string};
type Overview = {circuits:Circuit[]; recent:Lap[]};

const by = <T extends HTMLElement>(id:string) => document.getElementById(id) as T;
const select = by<HTMLSelectElement>("circuits");
const filter = by<HTMLInputElement>("filter");
let directory: Circuit[] = [];
let chosen: Circuit | undefined;
let pilot: Pilot | null = null;
let boardRequest = 0;
let searchRequest = 0;

const el = <K extends keyof HTMLElementTagNameMap>(tag:K, value?:string) => {
    const node = document.createElement(tag);
    if (value !== undefined) node.textContent = value;
    return node;
};

async function api<T>(path:string, options?:RequestInit):Promise<T> {
    const response = await fetch(path, options);
    if (response.status === 204) return undefined as T;
    const value = await response.json().catch(() => null);
    if (!response.ok) throw new Error(value?.error || "Не удалось выполнить запрос");
    return value as T;
}

function showNotice(id:string, message = "") {
    const node = by(id);
    node.hidden = !message;
    node.textContent = message;
}
function message(error:unknown):string { return error instanceof Error ? error.message : "Связь прервалась"; }
function rowsEmpty(text:string) {
    const cell = el("td", text);
    cell.colSpan = 4;
    cell.className = "empty";
    const row = el("tr");
    row.append(cell);
    by("results").replaceChildren(row);
}

function lapTime(ms:number):string {
    const minutes = Math.floor(ms / 60000);
    const seconds = String(Math.floor(ms / 1000) % 60).padStart(2, "0");
    return minutes + ":" + seconds + "." + String(ms % 1000).padStart(3, "0");
}
function lapMillis(input:string):number | undefined {
    const match = input.trim().match(/^(\d{1,2}):([0-5]\d)\.(\d{3})$/);
    if (!match) return undefined;
    const ms = (Number(match[1]) * 60 + Number(match[2])) * 1000 + Number(match[3]);
    return ms >= 1000 && ms < 3600000 ? ms : undefined;
}

function ghostLink(id:string) {
    const link = el("a", "Скачать");
    link.className = "file-link";
    link.href = "/api/ghost?lap=" + encodeURIComponent(id);
    link.setAttribute("download", "");
    return link;
}
function showBoard(laps:Lap[]) {
    if (!laps.length) return rowsEmpty("На этом заезде ещё нет опубликованных кругов.");
    let previous = -1, place = 0;
    by("results").replaceChildren(...laps.map((lap, index) => {
        if (lap.lap_ms !== previous) place = index + 1;
        previous = lap.lap_ms;
        const row = el("tr");
        const ghost = el("td");
        ghost.append(ghostLink(lap.id));
        row.append(el("td", String(place)), el("td", lap.pilot), el("td", lapTime(lap.lap_ms)), ghost);
        return row;
    }));
}

function displayActivity(laps:Lap[]) {
    by("recent-empty").hidden = !!laps.length;
    by("recent-empty").textContent = "Новые круги появятся здесь после публикации.";
    const date = new Intl.DateTimeFormat("ru", {day:"numeric", month:"short", hour:"2-digit", minute:"2-digit"});
    by("activity").replaceChildren(...laps.map(lap => {
        const item = el("li");
        const link = el("a", lap.track + " · " + lap.layout);
        link.href = "/?circuit=" + encodeURIComponent(lap.circuit_id) + "#board";
        link.addEventListener("click", event => {
            if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
            event.preventDefault();
            const known = directory.find(circuit => circuit.id === lap.circuit_id);
            const circuit = known || {id:lap.circuit_id, track:lap.track, layout:lap.layout,
                car:lap.car, revision:"", track_id:""};
            void choose(circuit);
            by("board").scrollIntoView();
        });
        const time = el("span", lapTime(lap.lap_ms)); time.className = "lap";
        const detail = el("span", lap.pilot + " · " + date.format(lap.published_ms)); detail.className = "metadata";
        const download = el("span"); download.className = "ghost"; download.append(ghostLink(lap.id));
        item.append(link, time, detail, download);
        return item;
    }));
}

function option(circuit:Circuit) {
    const item = el("option", [circuit.track, circuit.layout, circuit.car].join(" · "));
    item.value = circuit.id;
    return item;
}
function showDirectory(circuits:Circuit[]) {
    const choice = chosen && !circuits.some(value => value.id === chosen?.id) ? [chosen, ...circuits] : circuits;
    select.replaceChildren(...choice.map(option));
    if (!choice.length) select.append(el("option", "Заезды не найдены"));
    select.disabled = choice.length === 0;
    if (chosen) select.value = chosen.id;
}

async function choose(circuit?:Circuit) {
    const request = ++boardRequest;
    chosen = circuit;
    by("selection").hidden = !circuit;
    if (!circuit) return rowsEmpty("Добавь трассу и опубликуй первый круг.");
    showDirectory(directory);
    by("circuit-version").textContent = circuit.revision ? "Версия " + circuit.revision : circuit.car;
    const url = new URL(location.href);
    url.searchParams.set("circuit", circuit.id);
    history.replaceState(null, "", url);
    rowsEmpty("Загружаем результаты…");
    try {
        const rows = await api<Lap[]>("/api/board?circuit=" + encodeURIComponent(circuit.id));
        if (request === boardRequest) showBoard(rows);
    } catch (error) {
        if (request === boardRequest) rowsEmpty(message(error));
    }
}

async function overview() {
    const next = await api<Overview>("/api/overview");
    directory = next.circuits;
    displayActivity(next.recent);
    const preferred = new URL(location.href).searchParams.get("circuit");
    let circuit = directory.find(row => row.id === preferred);
    if (!circuit && preferred)
        circuit = await api<Circuit>("/api/circuit?id=" + encodeURIComponent(preferred));
    circuit = circuit || chosen || directory[0];
    showDirectory(directory);
    await choose(circuit);
}

select.addEventListener("change", () => {
    const circuit = directory.find(circuit => circuit.id === select.value);
    if (circuit) void choose(circuit);
});
let filterTimer: number | undefined;
async function search() {
    const request = ++searchRequest;
    try {
        const result = await api<Circuit[]>("/api/circuits?q=" + encodeURIComponent(filter.value.trim()));
        if (request !== searchRequest) return;
        directory = result;
        showDirectory(directory);
        if (!chosen && directory.length) await choose(directory[0]);
    } catch(error) {
        if (request === searchRequest) showNotice("notice", message(error));
    }
}
filter.addEventListener("input", () => {
    window.clearTimeout(filterTimer);
    filterTimer = window.setTimeout(search, 180);
});
by<HTMLFormElement>("filters").addEventListener("submit", event => {
    event.preventDefault();
    window.clearTimeout(filterTimer);
    void search();
});

const dialogs = {upload:by<HTMLDialogElement>("upload"), create:by<HTMLDialogElement>("create"), profile:by<HTMLDialogElement>("profile")};
document.querySelectorAll<HTMLButtonElement>("[data-close]").forEach(button =>
    button.addEventListener("click", () => button.closest("dialog")?.close()));

function requiresPilot(show:() => void) {
    if (!pilot) { location.assign("/auth/steam"); return; }
    show();
}
function identity(user:Pilot | null) {
    pilot = user;
    by("steam").hidden = !!user;
    const account = by<HTMLButtonElement>("account");
    account.hidden = !user;
    account.textContent = user?.name || "Профиль";
    by<HTMLInputElement>("pilot-name").value = user?.name || "";
}
function profile() { requiresPilot(() => { showNotice("profile-error"); dialogs.profile.showModal(); }); }
by("account").addEventListener("click", profile);
by("pair-start").addEventListener("click", profile);
by("open-create").addEventListener("click", () => requiresPilot(() => { showNotice("create-error"); dialogs.create.showModal(); }));
by("open-upload").addEventListener("click", () => requiresPilot(() => {
    if (!chosen) { showNotice("notice", "Добавь заезд перед загрузкой круга."); return; }
    showNotice("upload-error");
    by("upload-target").textContent = [chosen.track, chosen.layout, chosen.car].join(" · ");
    dialogs.upload.showModal();
}));

function submit(formId:string, errorId:string, action:(data:FormData) => Promise<void>) {
    const form = by<HTMLFormElement>(formId);
    form.addEventListener("submit", async event => {
        event.preventDefault();
        showNotice(errorId);
        const button = form.querySelector<HTMLButtonElement>("button[type=submit]");
        if (!button || button.disabled) return;
        button.disabled = true;
        try { await action(new FormData(form)); }
        catch (error) { showNotice(errorId, message(error)); }
        finally { button.disabled = false; }
    });
}
const json = (body:unknown):RequestInit => ({method:"POST", headers:{"Content-Type":"application/json"}, body:JSON.stringify(body)});

submit("create-form", "create-error", async form => {
    const next = await api<Circuit>("/api/circuits", json(Object.fromEntries(form)));
    chosen = next;
    history.replaceState(null, "", "/?circuit=" + next.id + "#board");
    dialogs.create.close();
    filter.value = "";
    await overview();
});
submit("upload-form", "upload-error", async form => {
    if (!chosen) throw new Error("Сначала выбери заезд");
    const ms = lapMillis(String(form.get("time")));
    const ghost = form.get("ghost");
    if (ms === undefined) throw new Error("Введи время в формате 1:24.591");
    if (!(ghost instanceof File) || ghost.size < 1 || ghost.size > 16 * 1024 * 1024) throw new Error("Выбери файл до 16 МиБ");
    const ext = ghost.name.toLowerCase().match(/\.(ghost|gh)$/)?.[0];
    if (!ext) throw new Error("Подойдут файлы .ghost и .gh");
    const id = chosen.id;
    const reply = await api<{created:boolean}>("/api/laps?circuit=" + id + "&extension=" + ext + "&lap_ms=" + ms,
        {method:"POST", body:ghost, headers:{"Content-Type":"application/octet-stream"}});
    dialogs.upload.close();
    by<HTMLFormElement>("upload-form").reset();
    showNotice("notice", reply.created ? "Круг опубликован." : "Этот круг уже есть в таблице.");
    await overview();
});
submit("profile-form", "profile-error", async form => {
    const result = await api<{name:string}>("/api/profile", json({name:form.get("name")}));
    if (pilot) identity({...pilot, name:result.name});
    dialogs.profile.close();
    await overview();
});
by("logout").addEventListener("click", async () => {
    try { await api("/api/logout", {method:"POST"}); identity(null); dialogs.profile.close(); }
    catch (error) { showNotice("profile-error", message(error)); }
});
by("issue-code").addEventListener("click", async () => {
    try {
        const result = await api<{token:string}>("/api/device", {method:"POST"});
        const input = by<HTMLInputElement>("code");
        input.value = result.token; input.hidden = false; input.select();
    } catch (error) { showNotice("profile-error", message(error)); }
});
by("revoke-code").addEventListener("click", async () => {
    try {
        await api("/api/device/revoke", {method:"POST"});
        by<HTMLInputElement>("code").value = ""; by("code").hidden = true;
        showNotice("profile-error", "Коды аннулированы.");
    } catch (error) { showNotice("profile-error", message(error)); }
});
by("copy-circuit").addEventListener("click", async () => {
    if (!chosen) return;
    try { await navigator.clipboard.writeText(chosen.id); showNotice("notice", "ID заезда скопирован."); }
    catch { showNotice("notice", "ID заезда " + chosen.id); }
});

const root = document.documentElement;
try { const stored = localStorage.getItem("hotlap-theme"); if (stored === "dark" || stored === "light") root.dataset.theme = stored; }
catch {}
by("theme").addEventListener("click", () => {
    const active = root.dataset.theme || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    root.dataset.theme = active === "dark" ? "light" : "dark";
    try { localStorage.setItem("hotlap-theme", root.dataset.theme); } catch {}
});

void api<{pilot:Pilot|null}>("/api/session").then(result => identity(result.pilot)).catch(error => showNotice("notice", message(error)));
void overview().catch(error => { rowsEmpty(message(error)); showNotice("notice", message(error)); });
