package org.springframework.samples.smartcheckin.user;

import java.security.Principal;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CompletableFuture;

import jakarta.validation.Valid;

import org.apache.commons.codec.binary.Base32;
import org.hibernate.Hibernate;
import org.springframework.beans.factory.annotation.Autowired;
import org.springframework.beans.factory.annotation.Value;
import org.springframework.data.domain.Page;
import org.springframework.data.domain.PageRequest;
import org.springframework.http.HttpStatus;
import org.springframework.http.ResponseEntity;
import org.springframework.transaction.annotation.Transactional;
import org.springframework.web.bind.annotation.RequestHeader;
import org.springframework.messaging.simp.SimpMessagingTemplate;
import org.springframework.samples.smartcheckin.auth.payload.request.TwoFactorVerifyRequest;
import org.springframework.samples.smartcheckin.auth.payload.response.MessageResponse;
import org.springframework.samples.smartcheckin.auth.payload.response.TwoFactorEnableResponse;
import org.springframework.samples.smartcheckin.auth.service.HaveIBeenPwnedService;
import org.springframework.samples.smartcheckin.auth.service.TwoFactorBackupCodeService;
import org.springframework.samples.smartcheckin.exceptions.AccessDeniedException;
import org.springframework.samples.smartcheckin.formation.Formation;
import org.springframework.samples.smartcheckin.formation.FormationAttendance;
import org.springframework.samples.smartcheckin.totp.TotpService;
import org.springframework.samples.smartcheckin.util.RestPreconditions;
import org.springframework.security.crypto.password.PasswordEncoder;
import org.springframework.mail.javamail.JavaMailSender;
import org.springframework.mail.SimpleMailMessage;
import org.springframework.web.bind.annotation.DeleteMapping;
import org.springframework.web.bind.annotation.GetMapping;
import org.springframework.web.bind.annotation.PathVariable;
import org.springframework.web.bind.annotation.PostMapping;
import org.springframework.web.bind.annotation.PutMapping;
import org.springframework.web.bind.annotation.RequestBody;
import org.springframework.web.bind.annotation.RequestMapping;
import org.springframework.web.bind.annotation.RequestParam;
import org.springframework.web.bind.annotation.ResponseStatus;
import org.springframework.web.bind.annotation.RestController;

import io.swagger.v3.oas.annotations.security.SecurityRequirement;
import jakarta.servlet.http.HttpServletRequest;
import org.springframework.samples.smartcheckin.auth.session.UserSessionService;
import org.springframework.samples.smartcheckin.configuration.jwt.JwtUtils;
import org.springframework.samples.smartcheckin.audit.Auditable;

import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

@RestController
@RequestMapping("/api/v1/users")
@SecurityRequirement(name = "bearerAuth")
@SuppressWarnings("java:S2638")
class UserRestController {

    private static final Logger logger = LoggerFactory.getLogger(UserRestController.class);

    private final UserService userService;
    private final AuthoritiesService authService;
    private final PasswordEncoder passwordEncoder;
    private final SimpMessagingTemplate messagingTemplate;
    private final TotpService totpService;
    private final TwoFactorBackupCodeService backupCodeService;
    private final HaveIBeenPwnedService haveIBeenPwnedService;
    private final UserSessionService userSessionService;
    private final JwtUtils jwtUtils;
    private static final String TOPIC_UPDATE_USERS = "/topic/users";
    private static final String UPDATE = "update";
    private static final SecureRandom SECURE_RANDOM = new SecureRandom();
    private final JavaMailSender javaMailSender;

    @Value("${app.mail.from:noreply@ejemplo.com}")
    private String mailFrom;

    @Value("${app.frontend.url:http://localhost:3000}")
    private String frontendUrl;

    @Autowired
    public UserRestController(UserService userService, AuthoritiesService authService, 
            PasswordEncoder passwordEncoder, SimpMessagingTemplate messagingTemplate, TotpService totpService,
            TwoFactorBackupCodeService backupCodeService, HaveIBeenPwnedService haveIBeenPwnedService,
            JavaMailSender javaMailSender, UserSessionService userSessionService, JwtUtils jwtUtils) {
        this.userService = userService;
        this.authService = authService;
        this.passwordEncoder = passwordEncoder;
        this.messagingTemplate = messagingTemplate;
        this.totpService = totpService;
        this.backupCodeService = backupCodeService;
        this.haveIBeenPwnedService = haveIBeenPwnedService;
        this.javaMailSender = javaMailSender;
        this.userSessionService = userSessionService;
        this.jwtUtils = jwtUtils;
    }

    @GetMapping
    public ResponseEntity<Object> findAll(@RequestParam(required = false) String auth,
                                          @RequestParam(required = false) String search,
                                          @RequestParam(required = false) Integer page,
                                          @RequestParam(required = false, defaultValue = "10") Integer size) {
        if (page != null) {
            Page<User> paged = userService.searchUsersPaged(auth, search, PageRequest.of(Math.max(0, page), Math.max(1, size)));
            return new ResponseEntity<>(paged, HttpStatus.OK);
        }

        List<User> res;
        if (auth != null && !auth.isBlank()) {
            res = (List<User>) userService.findAllByAuthority(auth);
        } else {
            res = (List<User>) userService.findApprovedUsers();
        }

        if (search != null && !search.isBlank() && res != null) {
            String q = search.toLowerCase().trim();
            res = res.stream().filter(u ->
                (u.getUsername() != null && u.getUsername().toLowerCase().contains(q)) ||
                (u.getFirstName() != null && u.getFirstName().toLowerCase().contains(q)) ||
                (u.getLastName() != null && u.getLastName().toLowerCase().contains(q)) ||
                (u.getPersonalCode() != null && u.getPersonalCode().toLowerCase().contains(q))
            ).toList();
        }

        return new ResponseEntity<>(res, HttpStatus.OK);
    }

    @GetMapping("authorities")
    public ResponseEntity<List<Authorities>> findAllAuths() {
        List<Authorities> res = (List<Authorities>) authService.findAll();
        return new ResponseEntity<>(res, HttpStatus.OK);
    }

    @GetMapping("/me")
    public ResponseEntity<User> getMyProfile() {
        User user = userService.findCurrentUser();
        return new ResponseEntity<>(user, HttpStatus.OK);
    }

    public static class NotificationPreferencesRequest {
        private Boolean emailNotificationsEnabled;
        private Boolean pushNotificationsEnabled;
        public Boolean getEmailNotificationsEnabled() { return emailNotificationsEnabled; }
        public void setEmailNotificationsEnabled(Boolean emailNotificationsEnabled) { this.emailNotificationsEnabled = emailNotificationsEnabled; }
        public Boolean getPushNotificationsEnabled() { return pushNotificationsEnabled; }
        public void setPushNotificationsEnabled(Boolean pushNotificationsEnabled) { this.pushNotificationsEnabled = pushNotificationsEnabled; }
    }

    @PutMapping("/me")
    @Auditable(action = "USER_UPDATE_PREFS", details = "User updated their profile preferences")
    public ResponseEntity<User> updateMyProfile(@RequestBody NotificationPreferencesRequest userUpdates) {
        User currentUser = userService.findCurrentUser();
        
        // Only allow updating safe fields, like notification preferences
        if (userUpdates.getEmailNotificationsEnabled() != null) {
            currentUser.setEmailNotificationsEnabled(userUpdates.getEmailNotificationsEnabled());
        }
        if (userUpdates.getPushNotificationsEnabled() != null) {
            currentUser.setPushNotificationsEnabled(userUpdates.getPushNotificationsEnabled());
        }
        
        User updated = userService.saveUser(currentUser);
        return new ResponseEntity<>(updated, HttpStatus.OK);
    }

    @DeleteMapping("/me")
    public ResponseEntity<Void> deleteMyAccount(
            @RequestHeader(value = "X-Confirm-Password", required = false) String headerPassword,
            @RequestBody(required = false) Map<String, String> body) {
        User user = userService.findCurrentUser();
        String password = headerPassword;
        if (password == null && body != null) {
            password = body.get("password");
        }
        if (password != null && !passwordEncoder.matches(password, user.getPassword())) {
            return new ResponseEntity<>(HttpStatus.FORBIDDEN);
        }
        userService.deleteUser(user.getId());
        return new ResponseEntity<>(HttpStatus.NO_CONTENT);
    }

    @GetMapping("me/formations")
    @Transactional(readOnly = true)
    public ResponseEntity<List<FormationAttendance>> getMyFormations() {
        User currentUser = userService.findCurrentUser();
        List<FormationAttendance> list = currentUser.getFormationAttendances();
        List<FormationAttendance> sanitized = list.stream().map(att -> {
            boolean hasCheckedIn = att.getCheckInDate() != null;
            boolean isClosed = att.getFormation() != null && 
                    (Boolean.TRUE.equals(att.getFormation().getIsClosed()) || "CLOSED".equalsIgnoreCase(String.valueOf(att.getFormation().getStatus())));

            if (!hasCheckedIn && !isClosed && att.getFormation() != null) {
                Formation orig = att.getFormation();
                Formation safeFormation = new Formation();
                safeFormation.setId(orig.getId());
                safeFormation.setName(orig.getName());
                safeFormation.setDescription(orig.getDescription());
                safeFormation.setFormationDate(orig.getFormationDate());
                safeFormation.setTrainer(orig.getTrainer());
                safeFormation.setLocation(orig.getLocation());
                safeFormation.setStatus(orig.getStatus());
                safeFormation.setIsClosed(orig.getIsClosed());
                safeFormation.setDocumentUrls(new ArrayList<>());

                FormationAttendance copy = new FormationAttendance();
                copy.setId(att.getId());
                copy.setUser(att.getUser());
                copy.setFormation(safeFormation);
                copy.setCheckInDate(att.getCheckInDate());
                copy.setCheckOutDate(att.getCheckOutDate());
                copy.setSignature(att.getSignature());
                copy.setWithinWorkingHours(att.getWithinWorkingHours());
                return copy;
            }
            if (att.getFormation() != null) {
                Hibernate.initialize(att.getFormation().getDocumentUrls());
            }
            return att;
        }).toList();
        return new ResponseEntity<>(sanitized, HttpStatus.OK);
    }

    @PutMapping("me/password")
    @Auditable(action = "PASSWORD_CHANGE", details = "User changed their password")
    public ResponseEntity<MessageResponse> changePassword(@RequestBody @Valid ChangePasswordRequest request, HttpServletRequest httpRequest) {
        User currentUser = userService.findCurrentUser();
        if (request.getCurrentPassword() == null || !passwordEncoder.matches(request.getCurrentPassword(), currentUser.getPassword())) {
            return ResponseEntity.badRequest().body(new MessageResponse("La contraseña actual no es correcta."));
        }
        if (request.getNewPassword() == null || request.getNewPassword().trim().length() < 6) {
            return ResponseEntity.badRequest().body(new MessageResponse("La nueva contraseña debe tener al menos 6 caracteres."));
        }
        if (!request.getNewPassword().equals(request.getConfirmPassword())) {
            return ResponseEntity.badRequest().body(new MessageResponse("La confirmación de la contraseña no coincide."));
        }
        if (haveIBeenPwnedService.isPasswordPwned(request.getNewPassword())) {
            return ResponseEntity.badRequest().body(new MessageResponse("La nueva contraseña ha aparecido en filtraciones de datos públicas conocidas (HaveIBeenPwned). Por favor, elige una contraseña más segura."));
        }
        currentUser.setPassword(passwordEncoder.encode(request.getNewPassword()));
        userService.saveUser(currentUser);
        if (userSessionService != null && jwtUtils != null && httpRequest != null) {
            try {
                String currentJwt = jwtUtils.extractJwtFromRequest(httpRequest);
                userSessionService.revokeOtherSessions(currentUser.getUsername(), currentJwt);
            } catch (Exception ignored) {
                // Ignore session revocation errors during password change
            }
        }
        return ResponseEntity.ok(new MessageResponse("Contraseña actualizada con éxito."));
    }

    @PostMapping("me/verify-password")
    @Auditable(action = "PASSWORD_VERIFY", details = "User verified current password for sensitive operation")
    public ResponseEntity<MessageResponse> verifyCurrentPassword(@RequestBody Map<String, String> body) {
        String password = body != null ? body.get("password") : null;
        User currentUser = userService.findCurrentUser();
        if (password == null || !passwordEncoder.matches(password, currentUser.getPassword())) {
            return ResponseEntity.badRequest().body(new MessageResponse("La contraseña introducida no es correcta."));
        }
        return ResponseEntity.ok(new MessageResponse("Contraseña válida."));
    }

    @PostMapping("2fa/setup")
    @Auditable(action = "2FA_SETUP_INIT", details = "User initiated 2FA setup")
    public ResponseEntity<Map<String, String>> setupTwoFactor(
            @RequestParam(required = false, defaultValue = "APP") String type,
            @RequestParam(required = false) String currentPassword,
            Principal principal) {
        User user = userService.findUser(principal.getName());
        if (Boolean.TRUE.equals(user.getTwoFactorEnabled()) 
                && (currentPassword == null || !passwordEncoder.matches(currentPassword, user.getPassword()))) {
            Map<String, String> err = new HashMap<>();
            err.put("message", "Se requiere la contrasena actual para reconfigurar el doble factor.");
            return ResponseEntity.status(HttpStatus.UNAUTHORIZED).body(err);
        }
        byte[] buffer = new byte[10];
        SECURE_RANDOM.nextBytes(buffer);
        String secret = new Base32().encodeAsString(buffer).replace("=", "");
        
        user.setTwoFactorSecret(secret);
        userService.saveUser(user);
        
        Map<String, String> response = new HashMap<>();
        response.put("secret", secret);
        
        if ("EMAIL".equalsIgnoreCase(type)) {
            String code = totpService.generateCode(secret);
            if (code != null) {
                try {
                    SimpleMailMessage mailMessage = new SimpleMailMessage();
                    if (mailFrom != null && !mailFrom.isBlank()) {
                        mailMessage.setFrom(mailFrom);
                    }
                    mailMessage.setTo(user.getEmail());
                    mailMessage.setSubject("Código de Verificación 2FA");
                    mailMessage.setText("Tu código de configuración de 2 factores es: " + code);
                    javaMailSender.send(mailMessage);
                    logger.info("Código de verificación 2FA enviado exitosamente por correo a {}", user.getEmail());
                } catch (Exception e) {
                    logger.error("Error al enviar código de verificación 2FA a {}: {}", user.getEmail(), e.getMessage());
                }
            }
        } else {
            String qrUri = String.format("otpauth://totp/SmartCheckin:%s?secret=%s&issuer=DistributionAcademy", user.getUsername(), secret);
            response.put("qrUri", qrUri);
        }
        
        return ResponseEntity.ok(response);
    }

    @PostMapping("2fa/enable")
    @Auditable(action = "2FA_ENABLE", details = "User enabled Two-Factor Authentication")
    public ResponseEntity<TwoFactorEnableResponse> enableTwoFactor(@RequestBody @Valid TwoFactorVerifyRequest request, Principal principal) {
        User user = userService.findUser(principal.getName());
        if (user.getTwoFactorSecret() != null && totpService.validateCode(user.getTwoFactorSecret(), request.getCode(), user.getUsername())) {
            user.setTwoFactorEnabled(true);
            if (request.getType() != null && !request.getType().isBlank()) {
                user.setTwoFactorType(request.getType());
            } else {
                user.setTwoFactorType("APP"); // Default
            }
            List<String> backupCodes = backupCodeService.generateBackupCodes(user);
            userService.saveUser(user);
            return ResponseEntity.ok(new TwoFactorEnableResponse("2FA activado correctamente.", backupCodes));
        }
        return ResponseEntity.badRequest().body(new TwoFactorEnableResponse("Código de verificación incorrecto.", null));
    }

    @PostMapping("2fa/backup-codes/regenerate")
    @Auditable(action = "2FA_BACKUP_CODES_REGENERATE", details = "User regenerated 2FA backup recovery codes")
    public ResponseEntity<TwoFactorEnableResponse> regenerateBackupCodes(Principal principal) {
        User user = userService.findUser(principal.getName());
        if (user.getTwoFactorEnabled() == null || !user.getTwoFactorEnabled()) {
            return ResponseEntity.badRequest().body(new TwoFactorEnableResponse("El doble factor debe estar activado para generar códigos de recuperación.", null));
        }
        List<String> backupCodes = backupCodeService.generateBackupCodes(user);
        return ResponseEntity.ok(new TwoFactorEnableResponse("Códigos de recuperación regenerados con éxito.", backupCodes));
    }

    @PostMapping("2fa/disable")
    @Auditable(action = "2FA_DISABLE", details = "User disabled Two-Factor Authentication")
    public ResponseEntity<MessageResponse> disableTwoFactor(@RequestBody @Valid TwoFactorVerifyRequest request, Principal principal) {
        User user = userService.findUser(principal.getName());
        if (user.getTwoFactorSecret() != null && totpService.validateCode(user.getTwoFactorSecret(), request.getCode(), user.getUsername())) {
            user.setTwoFactorEnabled(false);
            user.setTwoFactorSecret(null);
            if (user.getTwoFactorBackupCodes() != null) {
                user.getTwoFactorBackupCodes().clear();
            }
            userService.saveUser(user);
            return ResponseEntity.ok(new MessageResponse("2FA desactivado correctamente."));
        }
        return ResponseEntity.badRequest().body(new MessageResponse("Código de verificación incorrecto."));
    }

    @GetMapping(value = "{id}")
    public ResponseEntity<User> findById(@PathVariable("id") Integer id) {
        return new ResponseEntity<>(userService.findUser(id), HttpStatus.OK);
    }

    @GetMapping("pending")
    public ResponseEntity<List<User>> findPendingUsers() {
        List<User> pending = (List<User>) userService.findPendingUsers();
        return new ResponseEntity<>(pending, HttpStatus.OK);
    }

    @PutMapping("{userId}/approve")
    @Auditable(action = "USER_APPROVE", details = "Admin approved user")
    public ResponseEntity<MessageResponse> approveUser(@PathVariable("userId") Integer id) {
        User target = userService.findUser(id);
        RestPreconditions.checkNotNull(target, "User", "ID", id);
        target.setIsApproved(true);
        userService.saveUser(target);
        messagingTemplate.convertAndSend(TOPIC_UPDATE_USERS, UPDATE);

        CompletableFuture.runAsync(() -> sendApprovalEmail(target));
        return ResponseEntity.ok(new MessageResponse("Usuario aprobado con éxito."));
    }

    private void sendApprovalEmail(User target) {
        if (javaMailSender == null || target == null || target.getEmail() == null || target.getEmail().isBlank()) {
            return;
        }
        try {
            String baseUrl = "http://localhost:3000";
            if (frontendUrl != null && !frontendUrl.isBlank()) {
                baseUrl = frontendUrl.endsWith("/") 
                        ? frontendUrl.substring(0, frontendUrl.length() - 1) 
                        : frontendUrl;
            }
            String loginUrl = baseUrl + "/login";

            SimpleMailMessage mailMessage = new SimpleMailMessage();
            if (mailFrom != null && !mailFrom.isBlank()) {
                mailMessage.setFrom(mailFrom);
            }
            mailMessage.setTo(target.getEmail());
            mailMessage.setSubject("¡Tu cuenta en Smart Check-in ha sido aprobada!");
            String name = target.getFirstName() != null ? target.getFirstName() : target.getUsername();
            mailMessage.setText("Hola " + name + ",\n\n"
                + "¡Buenas noticias! Tu cuenta en Smart Check-in ha sido aprobada y activada por un administrador.\n\n"
                + "Detalles de acceso:\n"
                + "• Usuario: " + target.getUsername() + "\n"
                + "• Enlace de acceso: " + loginUrl + "\n\n"
                + "Ya puedes iniciar sesión en la plataforma y comenzar a registrar tus jornadas.\n\n"
                + "Saludos cordiales,\nEl equipo de Smart Check-in");
            logger.info("Enviando correo de aprobación de cuenta a {} (usuario: {})...", target.getEmail(), target.getUsername());
            javaMailSender.send(mailMessage);
            logger.info("Correo de aprobación de cuenta enviado con éxito a {}", target.getEmail());
        } catch (Exception e) {
            logger.error("No se pudo enviar el correo de aprobación a {}: {}", target.getEmail(), e.getMessage());
        }
    }

    @PostMapping
    @ResponseStatus(HttpStatus.CREATED)
    @Auditable(action = "USER_CREATE", details = "Admin created user")
    public ResponseEntity<User> create(@RequestBody @Valid UserRequestDTO request) {
        User user = request.toEntity();
        if (user.getPassword() != null) {
            user.setPassword(passwordEncoder.encode(user.getPassword()));
        }
        user.setIsApproved(true);
        User savedUser = userService.saveUser(user);
        messagingTemplate.convertAndSend(TOPIC_UPDATE_USERS, UPDATE);
        return new ResponseEntity<>(savedUser, HttpStatus.CREATED);
    }

    @PutMapping(value = "{userId}")
    @ResponseStatus(HttpStatus.OK)
    @Auditable(action = "USER_UPDATE", details = "Admin updated user")
    public ResponseEntity<User> update(@PathVariable("userId") Integer id, @RequestBody @Valid UserRequestDTO request) {
        User existing = userService.findUser(id);
        RestPreconditions.checkNotNull(existing, "User", "ID", id);
        boolean wasNotApproved = Boolean.FALSE.equals(existing.getIsApproved());
        User user = request.toEntity();

        if (user.getPassword() != null && !user.getPassword().isEmpty()) {
            user.setPassword(passwordEncoder.encode(user.getPassword()));
        }
        User updated = this.userService.updateUser(user, id);
        if (wasNotApproved && Boolean.TRUE.equals(updated.getIsApproved())) {
            CompletableFuture.runAsync(() -> sendApprovalEmail(updated));
        }
        messagingTemplate.convertAndSend(TOPIC_UPDATE_USERS, UPDATE);
        return new ResponseEntity<>(updated, HttpStatus.OK);
    }

    @DeleteMapping(value = "{userId}")
    @ResponseStatus(HttpStatus.OK)
    public ResponseEntity<MessageResponse> delete(@PathVariable("userId") int id) {
        RestPreconditions.checkNotNull(userService.findUser(id), "User", "ID", id);
        if (userService.findCurrentUser().getId() != id) {
            userService.deleteUser(id);
            messagingTemplate.convertAndSend(TOPIC_UPDATE_USERS, UPDATE);
            return new ResponseEntity<>(new MessageResponse("User deleted!"), HttpStatus.OK);
        } else
            throw new AccessDeniedException("You can't delete yourself!");
    }
}