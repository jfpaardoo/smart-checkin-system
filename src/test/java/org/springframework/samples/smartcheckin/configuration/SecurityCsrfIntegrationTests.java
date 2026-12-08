package org.springframework.samples.smartcheckin.configuration;

import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.get;
import static org.springframework.test.web.servlet.request.MockMvcRequestBuilders.post;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.cookie;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.jsonPath;
import static org.springframework.test.web.servlet.result.MockMvcResultMatchers.status;

import jakarta.servlet.http.Cookie;
import org.junit.jupiter.api.Test;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.boot.test.autoconfigure.web.servlet.AutoConfigureMockMvc;
import org.springframework.boot.test.context.SpringBootTest;
import org.springframework.http.MediaType;
import org.springframework.security.test.context.support.WithMockUser;
import org.springframework.test.web.servlet.MockMvc;
import org.springframework.test.web.servlet.MvcResult;

@SpringBootTest
@AutoConfigureMockMvc
class SecurityCsrfIntegrationTests {

    @Autowired
    private MockMvc mockMvc;

    private Cookie fetchXsrfCookie() throws Exception {
        MvcResult result = mockMvc.perform(get("/api/v1/auth/captcha-config"))
                .andExpect(status().isOk())
                .andExpect(cookie().exists("XSRF-TOKEN"))
                .andReturn();
        Cookie xsrfCookie = result.getResponse().getCookie("XSRF-TOKEN");
        assertNotNull(xsrfCookie);
        assertNotNull(xsrfCookie.getValue());
        return xsrfCookie;
    }

    @Test
    void getCaptchaConfigEmitsXsrfCookie() throws Exception {
        fetchXsrfCookie();
    }

    @Test
    void verify2faIsExemptFromCsrfProtection() throws Exception {
        mockMvc.perform(post("/api/v1/auth/verify-2fa")
                        .contentType(MediaType.APPLICATION_JSON)
                        .content("{\"username\":\"admin1\",\"code\":\"123456\",\"mfaToken\":\"invalid\"}"))
                .andExpect(status().isUnauthorized());
    }

    @Test
    @WithMockUser(username = "admin1", authorities = { "ADMIN" })
    void webauthnRegisterVerifyWithoutCsrfReturnsForbidden() throws Exception {
        mockMvc.perform(post("/api/v1/auth/webauthn/register/verify")
                        .contentType(MediaType.APPLICATION_JSON)
                        .content("{}"))
                .andExpect(status().isForbidden());
    }

    @Test
    @WithMockUser(username = "admin1", authorities = { "ADMIN" })
    void webauthnRegisterEndpointsAcceptMatchingSpaCsrfToken() throws Exception {
        Cookie xsrfCookie = fetchXsrfCookie();

        mockMvc.perform(post("/api/v1/auth/webauthn/register/options")
                        .cookie(xsrfCookie)
                        .header("X-XSRF-TOKEN", xsrfCookie.getValue())
                        .contentType(MediaType.APPLICATION_JSON))
                .andExpect(status().isOk())
                .andExpect(jsonPath("$.challenge").exists());

        // Con token CSRF válido, un payload vacío falla en validación (@Valid -> 400), nunca por CSRF (403)
        mockMvc.perform(post("/api/v1/auth/webauthn/register/verify")
                        .cookie(xsrfCookie)
                        .header("X-XSRF-TOKEN", xsrfCookie.getValue())
                        .contentType(MediaType.APPLICATION_JSON)
                        .content("{}"))
                .andExpect(status().isBadRequest());
    }

    @Test
    @WithMockUser(username = "admin1", authorities = { "ADMIN" })
    void logoutAcceptsMatchingSpaCsrfToken() throws Exception {
        Cookie xsrfCookie = fetchXsrfCookie();

        // Con token CSRF válido pasa el filtro CSRF y entra al controlador (400 porque no hay cookie JWT)
        mockMvc.perform(post("/api/v1/auth/logout")
                        .cookie(xsrfCookie)
                        .header("X-XSRF-TOKEN", xsrfCookie.getValue())
                        .contentType(MediaType.APPLICATION_JSON))
                .andExpect(status().isBadRequest());
    }

    @Test
    @WithMockUser(username = "emp1", authorities = { "EMPLOYEE" })
    void adminManualCheckinAndCheckoutForbiddenForEmployee() throws Exception {
        Cookie xsrfCookie = fetchXsrfCookie();

        mockMvc.perform(post("/api/v1/formations/1/attendances/5/checkin")
                        .cookie(xsrfCookie)
                        .header("X-XSRF-TOKEN", xsrfCookie.getValue())
                        .contentType(MediaType.APPLICATION_JSON))
                .andExpect(status().isForbidden());

        mockMvc.perform(post("/api/v1/formations/1/attendances/5/checkout")
                        .cookie(xsrfCookie)
                        .header("X-XSRF-TOKEN", xsrfCookie.getValue())
                        .contentType(MediaType.APPLICATION_JSON))
                .andExpect(status().isForbidden());
    }
}
