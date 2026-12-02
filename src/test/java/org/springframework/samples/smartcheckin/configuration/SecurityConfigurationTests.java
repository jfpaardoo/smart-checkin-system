package org.springframework.samples.smartcheckin.configuration;

import static org.junit.jupiter.api.Assertions.*;
import static org.mockito.Mockito.*;

import jakarta.servlet.FilterChain;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.springframework.mock.web.MockHttpServletRequest;
import org.springframework.mock.web.MockHttpServletResponse;
import org.springframework.security.access.hierarchicalroles.RoleHierarchy;
import org.springframework.security.core.authority.SimpleGrantedAuthority;
import org.springframework.security.crypto.password.PasswordEncoder;
import org.springframework.security.web.csrf.CsrfToken;
import org.springframework.security.web.csrf.DefaultCsrfToken;
import org.springframework.test.util.ReflectionTestUtils;
import org.springframework.web.cors.CorsConfigurationSource;

class SecurityConfigurationTests {

    @Test
    void testSecurityConfigurationBeans() {
        SecurityConfiguration config = new SecurityConfiguration();
        ReflectionTestUtils.setField(config, "allowedOrigins", new String[] { "http://localhost:3000" });

        PasswordEncoder encoder = config.passwordEncoder();
        assertNotNull(encoder);
        assertTrue(encoder.matches("password123", encoder.encode("password123")));

        RoleHierarchy hierarchy = config.roleHierarchy();
        assertNotNull(hierarchy);
        assertFalse(hierarchy.getReachableGrantedAuthorities(
                List.of(new SimpleGrantedAuthority("ADMIN"))).isEmpty());

        CorsConfigurationSource corsSource = config.corsConfigurationSource();
        assertNotNull(corsSource);
    }

    @Test
    void testSpaCsrfTokenRequestHandlerResolvesHeaderAndFormTokens() {
        SecurityConfiguration.SpaCsrfTokenRequestHandler handler =
                new SecurityConfiguration.SpaCsrfTokenRequestHandler();

        MockHttpServletRequest headerRequest = new MockHttpServletRequest();
        headerRequest.addHeader("X-XSRF-TOKEN", "plain-spa-token");
        CsrfToken token = new DefaultCsrfToken("X-XSRF-TOKEN", "_csrf", "plain-spa-token");

        assertEquals("plain-spa-token", handler.resolveCsrfTokenValue(headerRequest, token));

        MockHttpServletRequest formRequest = new MockHttpServletRequest();
        MockHttpServletResponse response = new MockHttpServletResponse();
        handler.handle(formRequest, response, () -> token);
        CsrfToken deferred = (CsrfToken) formRequest.getAttribute(CsrfToken.class.getName());
        assertNotNull(deferred);
        assertNotNull(deferred.getToken());
    }

    @Test
    void testCsrfCookieFilterMaterializesTokenAndContinuesChain() throws Exception {
        SecurityConfiguration.CsrfCookieFilter filter = new SecurityConfiguration.CsrfCookieFilter();
        MockHttpServletRequest request = new MockHttpServletRequest();
        MockHttpServletResponse response = new MockHttpServletResponse();
        CsrfToken csrfToken = mock(CsrfToken.class);
        request.setAttribute(CsrfToken.class.getName(), csrfToken);
        FilterChain filterChain = mock(FilterChain.class);

        filter.doFilter(request, response, filterChain);

        verify(csrfToken, times(1)).getToken();
        verify(filterChain, times(1)).doFilter(request, response);
    }

    @Test
    void testCsrfCookieFilterFallsBackToLegacyUnderscoreAttribute() throws Exception {
        SecurityConfiguration.CsrfCookieFilter filter = new SecurityConfiguration.CsrfCookieFilter();
        MockHttpServletRequest request = new MockHttpServletRequest();
        MockHttpServletResponse response = new MockHttpServletResponse();
        CsrfToken csrfToken = mock(CsrfToken.class);
        request.setAttribute("_csrf", csrfToken);
        FilterChain filterChain = mock(FilterChain.class);

        filter.doFilter(request, response, filterChain);

        verify(csrfToken, times(1)).getToken();
        verify(filterChain, times(1)).doFilter(request, response);
    }
}
