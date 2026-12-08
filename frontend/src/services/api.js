import axios from "axios";
import TokenService from "./token.service";

export function getCookieValue(name) {
    if (typeof document === "undefined" || !document.cookie) {
        return null;
    }
    const prefix = `${name}=`;
    const parts = document.cookie.split(";");
    for (const part of parts) {
        const trimmed = part.trim();
        if (trimmed.startsWith(prefix)) {
            try {
                return decodeURIComponent(trimmed.slice(prefix.length));
            } catch {
                return trimmed.slice(prefix.length);
            }
        }
    }
    return null;
}

const MUTATING_METHODS = new Set(["post", "put", "patch", "delete"]);

function hasHeader(headers, name) {
    if (!headers) {
        return false;
    }
    if (typeof headers.has === "function") {
        return headers.has(name);
    }
    return Boolean(headers[name]);
}

function setHeader(headers, name, value) {
    if (typeof headers?.set === "function") {
        headers.set(name, value);
        return headers;
    }
    const target = headers || {};
    target[name] = value;
    return target;
}

export function isLikelyCsrfError(err) {
    const config = err?.config;
    const response = err?.response;
    if (!config || !response || response.status !== 403 || config._csrfRetry || config.url === "/auth/signin") {
        return false;
    }
    const method = config.method?.toLowerCase();
    if (!method || !MUTATING_METHODS.has(method)) {
        return false;
    }
    const data = response.data;
    if (!data || data === "Forbidden") {
        return true;
    }
    if (typeof data === "object") {
        return data.error === "Forbidden" && (!data.message || data.message === "Forbidden");
    }
    return false;
}

const instance = axios.create({
    baseURL: "/api/v1",
    withCredentials: true,
    withXSRFToken: true,
    xsrfCookieName: "XSRF-TOKEN",
    xsrfHeaderName: "X-XSRF-TOKEN",
    timeout: 30000,
    headers: {
        "Content-Type": "application/json",
    },
});

let csrfBootstrapPromise = null;

async function ensureCsrfToken(forceRefresh = false) {
    if (!forceRefresh) {
        const existing = getCookieValue("XSRF-TOKEN");
        if (existing) {
            return existing;
        }
    }
    if (!csrfBootstrapPromise) {
        csrfBootstrapPromise = instance
            .get("/auth/captcha-config", { _skipCsrfBootstrap: true })
            .catch(() => null)
            .finally(() => {
                csrfBootstrapPromise = null;
            });
    }
    await csrfBootstrapPromise;
    return getCookieValue("XSRF-TOKEN");
}

instance.interceptors.request.use(async (config) => {
    try {
        localStorage.setItem("da_last_user_activity", Date.now().toString());
    } catch {
        // Ignorar
    }

    const method = config.method?.toLowerCase();
    if (method && MUTATING_METHODS.has(method) && !config._skipCsrfBootstrap && !hasHeader(config.headers, "X-XSRF-TOKEN")) {
        const xsrfToken = getCookieValue("XSRF-TOKEN") || (await ensureCsrfToken());
        if (xsrfToken) {
            config.headers = setHeader(config.headers, "X-XSRF-TOKEN", xsrfToken);
        }
    }

    return config;
});

instance.interceptors.response.use(
    (res) => {
        try {
            localStorage.setItem("da_last_user_activity", Date.now().toString());
        } catch {
            // Ignorar
        }
        return res;
    },
    async (err) => {
        const originalConfig = err.config;

        if (isLikelyCsrfError(err)) {
            originalConfig._csrfRetry = true;
            const freshToken = await ensureCsrfToken(true);
            if (freshToken) {
                originalConfig.headers = setHeader(originalConfig.headers, "X-XSRF-TOKEN", freshToken);
                return instance(originalConfig);
            }
        }

        if (originalConfig && originalConfig.url !== "/auth/signin" && err.response) {
            // Access Token was expired
            if (err.response.status === 401 && !originalConfig._retry) {
                originalConfig._retry = true;
                
                TokenService.removeUser();
                if (typeof window !== 'undefined' && !window.location.pathname.startsWith('/login') && !window.location.pathname.startsWith('/register')) {
                    window.location.href = '/login';
                }
            }
        }

        throw err;
    }
);

export default instance;