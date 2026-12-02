import axios from "axios";
import TokenService from "./token.service";

function getCookieValue(name) {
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

const instance = axios.create({
    baseURL: "/api/v1",
    withCredentials: true,
    xsrfCookieName: "XSRF-TOKEN",
    xsrfHeaderName: "X-XSRF-TOKEN",
    timeout: 30000,
    headers: {
        "Content-Type": "application/json",
    },
});

instance.interceptors.request.use((config) => {
    try {
        localStorage.setItem("da_last_user_activity", Date.now().toString());
    } catch {
        // Ignorar
    }

    const method = config.method?.toLowerCase();
    if (method && MUTATING_METHODS.has(method)) {
        const xsrfToken = getCookieValue("XSRF-TOKEN");
        if (xsrfToken && !config.headers?.["X-XSRF-TOKEN"]) {
            config.headers = config.headers || {};
            config.headers["X-XSRF-TOKEN"] = xsrfToken;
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