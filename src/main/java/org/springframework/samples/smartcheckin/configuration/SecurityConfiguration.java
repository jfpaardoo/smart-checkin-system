package org.springframework.samples.smartcheckin.configuration;

import jakarta.servlet.FilterChain;
import jakarta.servlet.ServletException;
import jakarta.servlet.http.HttpServletRequest;
import jakarta.servlet.http.HttpServletResponse;
import java.io.IOException;
import java.util.Arrays;
import java.util.Collections;
import java.util.function.Supplier;
import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.http.HttpMethod;
import org.springframework.samples.smartcheckin.configuration.jwt.AuthEntryPointJwt;
import org.springframework.samples.smartcheckin.configuration.jwt.AuthTokenFilter;
import org.springframework.samples.smartcheckin.configuration.jwt.JwtBlacklistService;
import org.springframework.samples.smartcheckin.configuration.jwt.JwtUtils;
import org.springframework.samples.smartcheckin.auth.session.UserSessionService;
import org.springframework.web.cors.CorsConfiguration;
import org.springframework.web.cors.CorsConfigurationSource;
import org.springframework.web.cors.UrlBasedCorsConfigurationSource;
import org.springframework.samples.smartcheckin.configuration.services.UserDetailsServiceImpl;
import org.springframework.security.access.hierarchicalroles.RoleHierarchy;
import org.springframework.security.access.hierarchicalroles.RoleHierarchyImpl;
import org.springframework.security.authentication.AuthenticationManager;
import org.springframework.security.config.annotation.authentication.configuration.AuthenticationConfiguration;
import org.springframework.security.config.annotation.method.configuration.EnableMethodSecurity;
import org.springframework.security.config.annotation.web.builders.HttpSecurity;
import org.springframework.security.config.annotation.web.configuration.EnableWebSecurity;
import org.springframework.security.config.Customizer;
import org.springframework.security.config.annotation.web.configurers.HeadersConfigurer;
import org.springframework.security.config.http.SessionCreationPolicy;
import org.springframework.security.crypto.bcrypt.BCryptPasswordEncoder;
import org.springframework.security.crypto.password.PasswordEncoder;
import org.springframework.security.web.SecurityFilterChain;
import org.springframework.security.web.authentication.UsernamePasswordAuthenticationFilter;
import org.springframework.security.web.authentication.www.BasicAuthenticationFilter;
import org.springframework.security.web.csrf.CookieCsrfTokenRepository;
import org.springframework.security.web.csrf.CsrfToken;
import org.springframework.security.web.csrf.CsrfTokenRequestAttributeHandler;
import org.springframework.security.web.csrf.CsrfTokenRequestHandler;
import org.springframework.security.web.csrf.XorCsrfTokenRequestAttributeHandler;
import org.springframework.security.web.util.matcher.RequestMatcher;
import org.springframework.util.StringUtils;
import org.springframework.web.filter.OncePerRequestFilter;
import org.springframework.web.util.WebUtils;
import org.springframework.boot.autoconfigure.security.servlet.PathRequest;
import org.springframework.beans.factory.annotation.Value;

@Configuration
@EnableWebSecurity
@EnableMethodSecurity
public class SecurityConfiguration {

    private static final String ADMIN = "ADMIN";
    private static final String HR_MANAGER = "HR_MANAGER";
    private static final String FORMATIONS_BASE = "/api/v1/formations";
    private static final String FORMATIONS_WILDCARD = "/api/v1/formations/**";

    // Intentional: XSRF-TOKEN must be readable by SPA JS (Axios) for the Double Submit Cookie CSRF pattern.
    @SuppressWarnings("java:S3330")
    private CookieCsrfTokenRepository createSpaCsrfTokenRepository() {
        CookieCsrfTokenRepository csrfTokenRepository = CookieCsrfTokenRepository.withHttpOnlyFalse();
        csrfTokenRepository.setCookiePath("/");
        csrfTokenRepository.setCookieCustomizer(cookie -> cookie.sameSite("Lax"));
        return csrfTokenRepository;
    }

    @Bean
    // CSRF is enforced for all cookie-authenticated endpoints; exemptions are strictly limited to
    // WebSocket handshake, OAuth callback, unauthenticated auth endpoints, and stateless Bearer clients.
    @SuppressWarnings("java:S4502")
    protected SecurityFilterChain configure(HttpSecurity http, AuthEntryPointJwt unauthorizedHandler,
            AuthTokenFilter authTokenFilter, RateLimitFilter rateLimitFilter) throws Exception {

        CookieCsrfTokenRepository csrfTokenRepository = createSpaCsrfTokenRepository();

        RequestMatcher statelessBearerMatcher = request -> {
            String authHeader = request.getHeader("Authorization");
            return authHeader != null && authHeader.startsWith("Bearer ") && WebUtils.getCookie(request, "jwt") == null;
        };

        http
                .cors(cors -> cors.configurationSource(corsConfigurationSource()))
                .csrf(csrf -> csrf
                        .csrfTokenRepository(csrfTokenRepository)
                        .csrfTokenRequestHandler(new SpaCsrfTokenRequestHandler())
                        .ignoringRequestMatchers(
                                "/ws/**",
                                "/api/v1/cloud-settings/oauth/callback",
                                "/api/v1/auth/signin",
                                "/api/v1/auth/signup",
                                "/api/v1/auth/forgot-password",
                                "/api/v1/auth/reset-password",
                                "/api/v1/auth/verify-2fa",
                                "/api/v1/auth/webauthn/login/**")
                        .ignoringRequestMatchers(statelessBearerMatcher))
                .sessionManagement(session -> session.sessionCreationPolicy(SessionCreationPolicy.STATELESS))
                .headers(headers -> headers
                        .frameOptions(HeadersConfigurer.FrameOptionsConfig::deny)
                        .xssProtection(HeadersConfigurer.XXssConfig::disable)
                        .contentTypeOptions(Customizer.withDefaults())
                        .httpStrictTransportSecurity(hsts -> hsts
                                .requestMatcher(request -> request.isSecure() || "https".equalsIgnoreCase(request.getHeader("X-Forwarded-Proto")))
                                .includeSubDomains(true)
                                .maxAgeInSeconds(31536000))
                        .contentSecurityPolicy(csp -> csp.policyDirectives(
                                "default-src 'self' https: data: blob:; script-src 'self' https://challenges.cloudflare.com 'unsafe-inline'; style-src 'self' https: 'unsafe-inline'; img-src 'self' https: data: blob:; font-src 'self' https: data:; connect-src 'self' https: wss:; frame-src 'self' https: https://challenges.cloudflare.com; object-src 'none'; base-uri 'self'; form-action 'self';"))
                        .addHeaderWriter((request, response) -> 
                            response.setHeader("Permissions-Policy", "camera=(self), geolocation=(self), microphone=(), payment=(), usb=()")
                        ))
                .exceptionHandling(exceptionHandling -> exceptionHandling.authenticationEntryPoint(unauthorizedHandler))

                .authorizeHttpRequests(auth -> auth
                        // 1. Peticiones CORS Preflight (OPTIONS)
                        .requestMatchers(HttpMethod.OPTIONS, "/**").permitAll()

                        // 2. Recursos estáticos, Service Worker y todas las rutas del cliente (SPA)
                        .requestMatchers(PathRequest.toStaticResources().atCommonLocations()).permitAll()
                        .requestMatchers(request -> {
                            String path = request.getServletPath();
                            if (path == null) return true;
                            return !path.startsWith("/api/")
                                    && !path.startsWith("/ws/")
                                    && !path.startsWith("/actuator/")
                                    && !path.startsWith("/swagger-ui")
                                    && !path.startsWith("/v3/api-docs")
                                    && !path.startsWith("/h2-console");
                        }).permitAll()

                        // 3. Swagger / OpenAPI (solo ADMIN)
                        .requestMatchers(
                                "/v3/api-docs/**",
                                "/swagger-ui.html",
                                "/swagger-ui/**",
                                "/swagger-resources/**")
                        .hasAuthority(ADMIN)

                        // 4. Endpoints de gestión de credenciales WebAuthn / Passkeys (deben ir antes de /api/v1/auth/**)
                        .requestMatchers(
                                "/api/v1/auth/webauthn/register/**",
                                "/api/v1/auth/webauthn/credentials",
                                "/api/v1/auth/webauthn/credentials/**")
                        .authenticated()

                        // 5. Diagnóstico de salud para balanceadores (público) y Actuator sensible (solo ADMIN)
                        .requestMatchers("/actuator/health", "/actuator/health/**").permitAll()
                        .requestMatchers("/actuator/**").hasAuthority(ADMIN)

                        // 6. Endpoints públicos (login, registro, 2FA, login biométrico)
                        .requestMatchers("/api/v1/auth/**", "/ws/**", "/api/v1/cloud-settings/oauth/callback").permitAll()
                        .requestMatchers(HttpMethod.GET, "/api/v1/companies").permitAll()

                        // 5. Perfil personal del usuario y configuración de 2FA
                        .requestMatchers(
                                "/api/v1/users/me",
                                "/api/v1/users/me/**",
                                "/api/v1/users/2fa/**",
                                "/api/v1/exports/me/export")
                        .authenticated()

                        // 6. Administración y HR
                        .requestMatchers("/api/v1/companies", "/api/v1/companies/**").hasAuthority(ADMIN)
                        .requestMatchers("/api/v1/users/pending", "/api/v1/users/*/approve").hasAnyAuthority(ADMIN, HR_MANAGER)
                        .requestMatchers("/api/v1/users", "/api/v1/users/**").hasAnyAuthority(ADMIN, HR_MANAGER)
                        .requestMatchers("/api/v1/analytics/**").hasAnyAuthority(ADMIN, HR_MANAGER)
                        .requestMatchers("/api/v1/exports/**").hasAnyAuthority(ADMIN, HR_MANAGER)
                        .requestMatchers("/api/v1/audit/**").hasAuthority(ADMIN)
                        .requestMatchers("/api/v1/cloud-settings/**").hasAuthority(ADMIN)
                        .requestMatchers("/h2-console/**").hasAuthority(ADMIN)

                        // 7. Formaciones (POST, PUT, DELETE restringidos a ADMIN)
                        .requestMatchers(HttpMethod.POST, FORMATIONS_BASE).hasAnyAuthority(ADMIN, HR_MANAGER)
                        .requestMatchers(HttpMethod.PUT, FORMATIONS_BASE, FORMATIONS_WILDCARD).hasAnyAuthority(ADMIN, HR_MANAGER)
                        .requestMatchers(HttpMethod.DELETE, FORMATIONS_BASE, FORMATIONS_WILDCARD).hasAnyAuthority(ADMIN, HR_MANAGER)

                        // 8. Formaciones GET y checkout permitidos para autenticados
                        .requestMatchers(FORMATIONS_BASE, FORMATIONS_WILDCARD).authenticated()

                        // 9. Endpoints TOTP restringidos a administradores / formadores
                        .requestMatchers("/api/v1/totp/**").hasAnyAuthority(ADMIN, HR_MANAGER)

                        // 10. Otros endpoints autenticados
                        .requestMatchers("/api/v1/ws/ticket").authenticated()
                        .requestMatchers("/api/v1/checkins/**").authenticated()
                        .requestMatchers("/api/v1/certificates/**").authenticated()
                        .requestMatchers("/api/v1/push/**").authenticated()
                        .requestMatchers("/api/v1/signatures/**").authenticated()

                        // 10. Denegar lo demás por defecto
                        .anyRequest().denyAll())

                .addFilterBefore(authTokenFilter, UsernamePasswordAuthenticationFilter.class)
                .addFilterAfter(rateLimitFilter, AuthTokenFilter.class)
                .addFilterAfter(new CsrfCookieFilter(), BasicAuthenticationFilter.class);
        return http.build();
    }

    static final class SpaCsrfTokenRequestHandler extends CsrfTokenRequestAttributeHandler {
        private final CsrfTokenRequestHandler delegate = new XorCsrfTokenRequestAttributeHandler();

        @Override
        public void handle(HttpServletRequest request, HttpServletResponse response, Supplier<CsrfToken> csrfToken) {
            this.delegate.handle(request, response, csrfToken);
        }

        @Override
        public String resolveCsrfTokenValue(HttpServletRequest request, CsrfToken csrfToken) {
            if (StringUtils.hasText(request.getHeader(csrfToken.getHeaderName()))) {
                return super.resolveCsrfTokenValue(request, csrfToken);
            }
            return this.delegate.resolveCsrfTokenValue(request, csrfToken);
        }
    }

    static final class CsrfCookieFilter extends OncePerRequestFilter {
        @Override
        protected void doFilterInternal(HttpServletRequest request, HttpServletResponse response, FilterChain filterChain)
                throws ServletException, IOException {
            CsrfToken csrfToken = (CsrfToken) request.getAttribute(CsrfToken.class.getName());
            if (csrfToken == null) {
                csrfToken = (CsrfToken) request.getAttribute("_csrf");
            }
            if (csrfToken != null) {
                csrfToken.getToken();
            }
            filterChain.doFilter(request, response);
        }
    }

    @Bean
    public RateLimitFilter rateLimitFilter() {
        return new RateLimitFilter();
    }

    @Bean
    public org.springframework.boot.web.servlet.FilterRegistrationBean<RateLimitFilter> rateLimitFilterRegistration(RateLimitFilter filter) {
        org.springframework.boot.web.servlet.FilterRegistrationBean<RateLimitFilter> registration =
                new org.springframework.boot.web.servlet.FilterRegistrationBean<>(filter);
        registration.setEnabled(false);
        return registration;
    }

    @Bean
    public AuthTokenFilter authenticationJwtTokenFilter(
            JwtUtils jwtUtils,
            UserDetailsServiceImpl userDetailsService,
            JwtBlacklistService jwtBlacklistService,
            UserSessionService userSessionService) {
        return new AuthTokenFilter(jwtUtils, userDetailsService, jwtBlacklistService, userSessionService);
    }

    @Bean
    public AuthenticationManager authenticationManager(AuthenticationConfiguration config) throws Exception {
        return config.getAuthenticationManager();
    }

    @Bean
    public PasswordEncoder passwordEncoder() {
        return new BCryptPasswordEncoder();
    }

    @Value("${app.cors.allowed-origins:http://localhost:3000}")
    private String[] allowedOrigins;

    @Bean
    @SuppressWarnings("java:S5122")
    public CorsConfigurationSource corsConfigurationSource() {
        CorsConfiguration configuration = new CorsConfiguration();
        if (allowedOrigins != null && allowedOrigins.length > 0) {
            configuration.setAllowedOriginPatterns(Arrays.asList(allowedOrigins));
        } else {
            configuration.setAllowedOriginPatterns(Collections.emptyList());
        }
        configuration.setAllowedMethods(Arrays.asList("GET", "POST", "PUT", "DELETE", "OPTIONS", "PATCH"));
        configuration.setAllowedHeaders(Arrays.asList("*"));
        configuration.setAllowCredentials(true);

        UrlBasedCorsConfigurationSource source = new UrlBasedCorsConfigurationSource();
        source.registerCorsConfiguration("/**", configuration);
        return source;
    }

    @Bean
    public RoleHierarchy roleHierarchy() {
        return RoleHierarchyImpl.fromHierarchy("ADMIN > HR_MANAGER \n HR_MANAGER > EMPLOYEE");
    }
}